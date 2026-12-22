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

//! Corpus-wide multi-module declaration guard (card CONTRACT-VIEW-PROJECTION-CHECK).
//!
//! Every function declared in more than one `.qv` contract module must be
//! paired by either a declarative `quant #view_of <module>;` clause in the
//! `.qv` corpus or an entry in `REGISTERED_RELATIONS`, must pass its relation
//! check, and must match the reviewed lockfile `providers/contract-views.lock`
//! maintained by `quirin-audit views --sync` / `providers/contracts.py sync`.

#[path = "support/contract_corpus.rs"]
mod contract_corpus;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use qcore_contract::contract_views::{
    REGISTERED_RELATIONS, census_pairs, read_corpus, verify_views_lock,
};

fn corpus() -> BTreeMap<String, String> {
    contract_corpus::sources()
        .into_iter()
        .map(|(logical, path)| {
            let text = contract_corpus::text(&logical, &path);
            (logical, text)
        })
        .collect()
}

#[test]
fn every_multi_module_declaration_is_a_registered_checked_relation() {
    let modules = corpus();
    let lock_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../providers/contract-views.lock");
    let lock_text = fs::read_to_string(&lock_path).unwrap_or_else(|error| {
        panic!(
            "failed to read {}: {error}; run `quirin-audit views --sync`",
            lock_path.display()
        )
    });
    let report =
        verify_views_lock(&modules, REGISTERED_RELATIONS, &lock_text).unwrap_or_else(|errors| {
            panic!(
                "multi-module declaration guard refused the corpus:\n{}",
                errors.join("\n")
            )
        });
    // Every pair is a checked relation, or the two declarations are for
    // different targets and are never both in force.
    assert_eq!(
        census_pairs(&report.census).len(),
        report.relations.len() + report.platform_pairs
    );
}

/// The library's own corpus reader and this test's discovery agree module for
/// module, byte for byte, so the census the report publishes is the corpus the
/// corpus test pins.
#[test]
fn the_census_reads_the_corpus_the_corpus_test_reads() {
    let index = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../contract/corpus.json");
    assert_eq!(read_corpus(&index).unwrap(), corpus());
}
