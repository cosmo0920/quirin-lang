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

//! File-scope scalar variable declarations (`QCore.ScalarGlobalAndMemberAddr`).
//!
//! Kept outside [`crate::typed_field_access`] so the reading-site evidence
//! artifact pin on `typed_field_access.rs` remains byte-identical.

use std::collections::BTreeMap;

use crate::typed_field_access::{TypedAccessModel, is_name};

const ARITHMETIC_KEYWORDS: &[&str] = &[
    "char", "short", "int", "long", "signed", "unsigned", "float", "double", "_Bool",
];

const IGNORED_SPECIFIERS: &[&str] = &[
    "const",
    "restrict",
    "__restrict",
    "__restrict__",
    "static",
    "register",
    "extern",
    "auto",
    "inline",
    "_Noreturn",
    "_Thread_local",
    "__extension__",
    "__inline",
    "__inline__",
];

const REJECTING_QUALIFIERS: &[&str] = &["volatile", "_Atomic"];

/// File-scope scalar variables (`static int flag = 0;`), mapped to whether
/// **every** file-scope declaration of that name resolves to a plain scalar
/// with zero pointer levels. `false` is absorbing so any non-scalar or
/// conflicting declaration retires the fact.
#[derive(Clone, Debug, Default)]
pub(crate) struct FileScopeScalars {
    scalars: BTreeMap<String, bool>,
}

impl FileScopeScalars {
    /// Record file-scope (brace depth 0) scalar variable declarations such as
    /// `static int convert_nan_to_null = 0;`. Any conflicting or non-scalar
    /// declaration absorbs `false`.
    pub(crate) fn read(texts: &[&str], model: &TypedAccessModel) -> Self {
        let mut scalars = BTreeMap::new();
        let mut depth = 0usize;
        let mut index = 0usize;
        while index < texts.len() {
            match texts[index] {
                "{" => {
                    depth += 1;
                    index += 1;
                    continue;
                }
                "}" => {
                    depth = depth.saturating_sub(1);
                    index += 1;
                    continue;
                }
                _ if depth > 0 => {
                    index += 1;
                    continue;
                }
                _ => {}
            }
            if !is_name(texts[index]) || !matches!(texts.get(index + 1), Some(&";") | Some(&"=")) {
                index += 1;
                continue;
            }
            let mut start = index;
            while start > 0 {
                let previous = texts[start - 1];
                if previous == "*"
                    || IGNORED_SPECIFIERS.contains(&previous)
                    || REJECTING_QUALIFIERS.contains(&previous)
                    || matches!(previous, "struct" | "union" | "enum" | "typedef")
                    || is_name(previous)
                    || ARITHMETIC_KEYWORDS.contains(&previous)
                    || previous == "void"
                {
                    start -= 1;
                    continue;
                }
                break;
            }
            if start == index || (start > 0 && !matches!(texts[start - 1], ";" | "}")) {
                index += 1;
                continue;
            }
            let prefix = &texts[start..index];
            let scalar = !prefix.is_empty()
                && !prefix.contains(&"typedef")
                && !prefix.contains(&"*")
                && model.scalar_type_name(prefix);
            scalars
                .entry(texts[index].to_owned())
                .and_modify(|agreed: &mut bool| *agreed &= scalar)
                .or_insert(scalar);
            index += 1;
        }
        Self { scalars }
    }

    /// Whether every file-scope declaration of `name` in this unit is a plain
    /// scalar variable (zero `*`, no array/struct/union).
    pub(crate) fn is_file_scope_scalar(&self, name: &str) -> bool {
        self.scalars.get(name).copied().unwrap_or(false)
    }
}
