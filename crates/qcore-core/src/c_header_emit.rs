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

//! Composable, deterministic C11 header and prelude deduplication for C
//! emitters (`CUnitBuilder`, `CHeader`).
//!
//! When multiple independent C emitter components (e.g., array-refinement,
//! value-refinement, diagnostic-log) are composed into one C11 translation
//! unit, [`CUnitBuilder`] tracks required `#include` directives in a
//! deterministic [`BTreeSet`] and named runtime preludes in a [`BTreeMap`] so
//! that:
//! - every header (such as `<stddef.h>`, `<stdint.h>`, `<stdlib.h>`) is emitted
//!   **at most once**, in canonical deterministic order;
//! - every named prelude is emitted **at most once**; and
//! - registering two conflicting bodies under the same prelude ID fails closed
//!   with [`ComposeError::PreludeConflict`].

use std::collections::{BTreeMap, BTreeSet};

/// Canonical C header identifier for deduplicated `#include` emission.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CHeader {
    IntTypes,
    Limits,
    StdBool,
    StdDef,
    StdInt,
    StdIo,
    StdLib,
    String,
    /// System header `<name>` not covered by the standard variants.
    System(String),
    /// Local quoted header `"name"`.
    Local(String),
}

impl CHeader {
    /// Render the canonical `#include` directive line (without trailing newline).
    #[must_use]
    pub fn directive(&self) -> String {
        match self {
            Self::IntTypes => "#include <inttypes.h>".to_owned(),
            Self::Limits => "#include <limits.h>".to_owned(),
            Self::StdBool => "#include <stdbool.h>".to_owned(),
            Self::StdDef => "#include <stddef.h>".to_owned(),
            Self::StdInt => "#include <stdint.h>".to_owned(),
            Self::StdIo => "#include <stdio.h>".to_owned(),
            Self::StdLib => "#include <stdlib.h>".to_owned(),
            Self::String => "#include <string.h>".to_owned(),
            Self::System(name) => format!("#include <{name}>"),
            Self::Local(name) => format!("#include \"{name}\""),
        }
    }
}

/// Fail-closed error when composing two C units with conflicting named preludes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeError {
    PreludeConflict { id: String },
}

/// Composable C11 translation-unit builder with deterministic header and
/// prelude deduplication.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CUnitBuilder {
    headers: BTreeSet<CHeader>,
    preludes: BTreeMap<String, String>,
    sections: Vec<String>,
}

impl CUnitBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a required header; duplicate calls are idempotent.
    pub fn include(&mut self, header: CHeader) -> &mut Self {
        self.headers.insert(header);
        self
    }

    /// Record multiple required headers; duplicates are deduplicated.
    pub fn include_all(&mut self, headers: impl IntoIterator<Item = CHeader>) -> &mut Self {
        self.headers.extend(headers);
        self
    }

    /// Whether `header` has already been registered.
    #[must_use]
    pub fn has_header(&self, header: &CHeader) -> bool {
        self.headers.contains(header)
    }

    /// Register a named runtime prelude (e.g. `"qcore.value_refinement.v1"`).
    /// Idempotent when the same `(id, body)` is registered twice; fails closed
    /// with [`ComposeError::PreludeConflict`] if `id` already exists with a
    /// different `body`.
    pub fn add_prelude(
        &mut self,
        id: impl Into<String>,
        body: impl Into<String>,
    ) -> Result<&mut Self, ComposeError> {
        let id = id.into();
        let body = body.into();
        if let Some(existing) = self.preludes.get(&id) {
            if existing != &body {
                return Err(ComposeError::PreludeConflict { id });
            }
            return Ok(self);
        }
        self.preludes.insert(id, body);
        Ok(self)
    }

    /// Append a C declaration or function definition section.
    pub fn push_section(&mut self, code: impl Into<String>) -> &mut Self {
        let code = code.into();
        if !code.is_empty() {
            self.sections.push(code);
        }
        self
    }

    /// Compose another [`CUnitBuilder`] into `self`, deduplicating headers and
    /// named preludes and preserving section order.
    pub fn compose(&mut self, other: Self) -> Result<&mut Self, ComposeError> {
        self.headers.extend(other.headers);
        for (id, body) in other.preludes {
            self.add_prelude(id, body)?;
        }
        self.sections.extend(other.sections);
        Ok(self)
    }

    /// Render the complete C11 translation unit with deduplicated `#include`s,
    /// deduplicated named preludes, and all body sections.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        for header in &self.headers {
            out.push_str(&header.directive());
            out.push('\n');
        }
        for prelude in self.preludes.values() {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(prelude.trim_start_matches('\n'));
            if !out.ends_with('\n') {
                out.push('\n');
            }
        }
        for section in &self.sections {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(section.trim_start_matches('\n'));
            if !out.ends_with('\n') {
                out.push('\n');
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_headers_and_preludes_are_emitted_once_in_deterministic_order() {
        let mut a = CUnitBuilder::new();
        a.include_all([CHeader::StdLib, CHeader::StdDef, CHeader::StdInt]);
        a.add_prelude("p.shared", "typedef int q_shared_t;\n")
            .unwrap();
        a.push_section("int f(void) { return 1; }\n");

        let mut b = CUnitBuilder::new();
        b.include_all([CHeader::StdDef, CHeader::StdInt, CHeader::StdBool]);
        b.add_prelude("p.shared", "typedef int q_shared_t;\n")
            .unwrap();
        b.push_section("int g(void) { return 2; }\n");

        a.compose(b).unwrap();
        let rendered = a.render();
        assert_eq!(rendered.matches("#include <stddef.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdint.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdlib.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdbool.h>").count(), 1);
        assert_eq!(rendered.matches("typedef int q_shared_t;").count(), 1);
        assert!(rendered.contains("int f(void)"));
        assert!(rendered.contains("int g(void)"));
    }

    #[test]
    fn conflicting_prelude_under_same_id_fails_closed() {
        let mut unit = CUnitBuilder::new();
        unit.add_prelude("p.v1", "typedef int t;\n").unwrap();
        let err = unit.add_prelude("p.v1", "typedef long t;\n").unwrap_err();
        assert_eq!(
            err,
            ComposeError::PreludeConflict {
                id: "p.v1".to_owned()
            }
        );
    }
}
