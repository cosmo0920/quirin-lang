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

//! Card **RUST-SIDE-CONTRACT-MIGRATION** phase 3 (gateway rule 38c as
//! amended): the C library functions whose call `F(r->CELL);` rule 38c reads
//! as the cell's `#stale`, bound from quirin-provider-libc's literal-fact
//! module `libc/descriptor_close.qv` (`closes_descriptor_argument == 0`)
//! instead of the name `close` matched in Rust.
//!
//! The binding is `qcore_contract::literal_facts` (`QCore.LiteralFactBinding`),
//! total or refused. A refused binding admits no closer: the statement is then
//! read by its own lowering alone, which on a caller's record is rule 38d's
//! access-gate refusal, and on any other record the statement's own reading,
//! exactly as for a call rule 38c does not read.

use qcore_contract::literal_facts::{DESCRIPTOR_CLOSE, DeclaredCallees};

/// quirin-provider-libc's descriptor-close declaration. The module is the
/// provider's reviewed text; its digest is checked against that crate's
/// `contract-inventory.lock` by the tests.
pub const LIBC_DESCRIPTOR_CLOSE: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/descriptor_close.qv");

/// The logical path of [`LIBC_DESCRIPTOR_CLOSE`] in quirin-provider-libc.
pub const LIBC_DESCRIPTOR_CLOSE_MODULE: &str = "libc/descriptor_close.qv";

/// The production binding: quirin-provider-libc's module alone.
#[must_use]
pub fn declared() -> &'static DeclaredCallees {
    static DECLARED: std::sync::OnceLock<DeclaredCallees> = std::sync::OnceLock::new();
    DECLARED
        .get_or_init(|| DeclaredCallees::from_modules(DESCRIPTOR_CLOSE, &[LIBC_DESCRIPTOR_CLOSE]))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::legacy_c::descriptor_cells_route::{
        ProtocolSpec, ProtocolStep, statement_step_with,
    };

    /// Parity: the module binds exactly the name the Rust match read
    /// (`callee == "close"`, base 49f268f62).
    #[test]
    fn the_declared_closer_is_the_former_name() {
        let closers = declared();
        assert_eq!(closers.refusal(), None);
        assert_eq!(
            closers
                .callees()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["close"]
        );
    }

    /// The gateway reads the provider's reviewed text: its digest is the one
    /// quirin-provider-libc's `contract-inventory.lock` records.
    #[test]
    fn the_descriptor_close_module_is_the_locked_one() {
        let lock: serde_json::Value = serde_json::from_str(include_str!(
            "../../../providers/quirin-provider-libc/contract-inventory.lock"
        ))
        .unwrap();
        assert_eq!(lock["crate"], "quirin-provider-libc");
        assert_eq!(
            lock["files"][LIBC_DESCRIPTOR_CLOSE_MODULE]["sha256"].as_str(),
            Some(qcore_schemas::digest::sha256_hex(LIBC_DESCRIPTOR_CLOSE.as_bytes()).as_str())
        );
    }

    fn specs() -> BTreeMap<String, Vec<ProtocolSpec>> {
        BTreeMap::from([(
            "mk_event".to_owned(),
            vec![ProtocolSpec {
                record: "mk_event".to_owned(),
                cells: vec![("fd".to_owned(), "fd".to_owned())],
                guard: "status".to_owned(),
                op: qcore_schemas::descriptor_cell::ProtocolGuard::NotMinusOne,
                hosts: Vec::new(),
                live_set: None,
                absent_set: None,
            }],
        )])
    }

    fn step(words: &[&str], closers: &DeclaredCallees) -> Option<ProtocolStep> {
        let record_of = |name: &str| (name == "r").then(|| "mk_event".to_owned());
        statement_step_with(words, &record_of, &|_| true, &specs(), closers)
    }

    /// A declared closer's call on a protocol cell is the cell's close; an
    /// undeclared callee and a refused binding read no close.
    #[test]
    fn only_a_declared_closer_closes_a_protocol_cell() {
        let close = ["close", "(", "r", "->", "fd", ")", ";"];
        assert!(matches!(
            step(&close, declared()),
            Some(ProtocolStep::Close { ref path, .. }) if path == "fd"
        ));
        let other = ["shutdown", "(", "r", "->", "fd", ")", ";"];
        assert_eq!(step(&other, declared()), None);
        let refused = DeclaredCallees::from_modules(
            DESCRIPTOR_CLOSE,
            &[LIBC_DESCRIPTOR_CLOSE, LIBC_DESCRIPTOR_CLOSE],
        );
        assert_eq!(refused.refusal(), Some("literal-fact-duplicate"));
        assert_eq!(step(&close, &refused), None);
        // A module of another fact refuses too.
        let wrong = DeclaredCallees::from_modules(
            DESCRIPTOR_CLOSE,
            &[&LIBC_DESCRIPTOR_CLOSE.replace(
                "closes_descriptor_argument == 0",
                "closes_descriptor_argument == 1",
            )],
        );
        assert_eq!(wrong.refusal(), Some("literal-fact-value"));
        assert_eq!(step(&close, &wrong), None);
    }
}
