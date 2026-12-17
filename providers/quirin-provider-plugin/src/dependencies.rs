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

//! Which modules of a user crate state a **contract dependency** (card FQ-83,
//! follow-up CONNECT-SDK-LOAD-PATH-DEPENDENCIES).
//!
//! A user load path records each crate's declared cross-crate dependencies
//! (`linkage_contract_v1` links and cross-crate `contract inherit`
//! directives, contract spec C15.2) in its `contract_dependencies` entry,
//! with the target's lock digest and crate version. `quirin-plugin
//! load-path` does **not** write that entry: this SDK links no core crate and
//! has no clause reader, and the identity it records lives in the target
//! crate's lock. `quirin-audit plugin views --load-path FILE --write` writes
//! it with the loader's own reader
//! (`qcore_contract::contract_dependency::scan_module`), and the core manifest
//! reader refuses (`QI014`) a load path whose entry differs from the modules'
//! texts. So the workflow is two steps, and this module only tells the user
//! when the second one is needed.
//!
//! The reading is lexical and deliberately **over-approximate**: it flags a
//! module whenever its text could carry a dependency the core reader records
//! (any `quant #link` introducer, any `linkage_contract_v1` marker, any
//! `contract inherit` whose target is not the crate's own namespace),
//! comments included. A false positive costs one reminder; a false negative would leave
//! a user to meet `QI014` without one. Nothing here decides a load path: the
//! core reader stays the only authority, and the providers conformance test
//! `sdk_dependency_reminder_covers_the_core_scanner` checks that every module
//! the core scanner records a dependency for is flagged here.

use crate::user_crate::UserCrate;

/// The tokens of `text`: identifier-shaped words, `::`, and single
/// punctuation characters; whitespace separates.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            index += 1;
        } else if byte.is_ascii_alphanumeric() || byte == b'_' {
            let start = index;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
            {
                index += 1;
            }
            out.push(&text[start..index]);
        } else if byte == b':' && bytes.get(index + 1) == Some(&b':') {
            out.push("::");
            index += 2;
        } else {
            // One character, whole (a non-ASCII character is several bytes).
            let width = text[index..].chars().next().map_or(1, char::len_utf8);
            out.push(&text[index..index + width]);
            index += width;
        }
    }
    out
}

/// Whether `text`, a module of the crate whose derived namespace is
/// `own_namespace`, may state a contract dependency the core records in the
/// load path's `contract_dependencies` (over-approximate; see the module
/// documentation).
#[must_use]
pub fn may_declare_contract_dependencies(text: &str, own_namespace: &str) -> bool {
    let tokens = tokens(text);
    tokens
        .iter()
        .enumerate()
        .any(|(index, token)| match *token {
            "linkage_contract_v1" => true,
            // `quant #link`: a link clause or a module-level link import. A
            // bound variable spelled `#link` (`forall (#link: link)`) is not one.
            "#" => {
                index > 0 && tokens[index - 1] == "quant" && tokens.get(index + 1) == Some(&"link")
            }
            "inherit" => {
                index > 0
                && tokens[index - 1] == "contract"
                // An inherit directive within the crate's own namespace is
                // not recorded; anything else, malformed included, is flagged.
                && !(tokens.get(index + 1) == Some(&own_namespace)
                    && tokens.get(index + 2) == Some(&"::"))
            }
            _ => false,
        })
}

/// The modules of `krate` that may state a contract dependency, sorted.
#[must_use]
pub fn dependency_modules(krate: &UserCrate) -> Vec<String> {
    krate
        .modules
        .iter()
        .filter(|(_, text)| may_declare_contract_dependencies(text, &krate.namespace))
        .map(|(module, _)| module.clone())
        .collect()
}

/// The reminder printed for `krate` by `quirin-plugin check` and
/// `quirin-plugin load-path`, or `None` when no module needs it.
#[must_use]
pub fn reminder(krate: &UserCrate, load_path: &str) -> Option<String> {
    let modules = dependency_modules(krate);
    (!modules.is_empty()).then(|| {
        format!(
            "{}: {} module(s) state contract dependencies ({}); `quirin-plugin load-path` does \
             not record them: run `quirin-audit plugin views --load-path {load_path} --write` \
             after it, or the audit refuses the load path (QI014)",
            krate.name,
            modules.len(),
            modules.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::may_declare_contract_dependencies as flagged;

    #[test]
    fn links_markers_and_cross_crate_inherits_are_flagged() {
        // A link clause, a grouped link, a module-level link import.
        assert!(flagged(
            "extern fn f() -> unit contract { requires linkage_contract_v1; \
             quant #link libc::calloc; };",
            "acme"
        ));
        assert!(flagged(
            "premises { link { quant # link libc::calloc; }; };",
            "acme"
        ));
        assert!(flagged("#include libc::calloc as quant #link;", "acme"));
        // The marker alone (the core refuses it without a link, QL002).
        assert!(flagged("requires linkage_contract_v1;", "acme"));
        // A cross-crate inherit, and a malformed one.
        assert!(flagged("contract inherit libc::calloc;", "acme"));
        assert!(flagged("contract\n  inherit\tlibc :: calloc;", "acme"));
        assert!(flagged("contract inherit;", "acme"));
        // A comment is not told apart: over-approximate by design.
        assert!(flagged("// quant #link libc::calloc", "acme"));
    }

    #[test]
    fn plain_and_own_namespace_modules_are_not_flagged() {
        assert!(!flagged(
            "extern fn acme_pool_get() -> ptr<mut, u8> contract { \
             requires resource_contract_v1; ensures normal resource_return_owned(nullable); };",
            "acme"
        ));
        assert!(!flagged("contract inherit acme::acme_pool_get;", "acme"));
        assert!(!flagged("#include acme::pool;", "acme"));
        assert!(!flagged("quant linked; inherit x;", "acme"));
        assert!(!flagged("", "acme"));
        // A bound variable named `#link` in a quantified condition.
        assert!(!flagged(
            "quant condition entry #r(#field_link: predicate<link>) = \
             forall (#link: link) { #field_link(#link) };",
            "acme"
        ));
    }
}
