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

//! Unit pins for card OUT-SLOT-REWRITE-AFTER-OWN-TEST (rule 74l amended):
//! the rewrite vectors against rule 85's `mode` over W4's `out_mode`, and the
//! operand split.

use std::collections::BTreeMap;

use qcore_schemas::contract::ResourceKind;

use super::*;
use crate::legacy_c::{ExitObservation, OutSlotValue, ReturnedValue, SiteDisposition};

fn exit(spelling: &str) -> ExitObservation {
    let site = |disposition| OutSlotValue::Site {
        site: 7,
        nullable: false,
        disposition,
        kind: ResourceKind::Heap,
    };
    let value = match spelling {
        "null" => OutSlotValue::Null,
        "ambiguous" => OutSlotValue::Ambiguous,
        "site-live" => site(SiteDisposition::Live),
        "site-released" => site(SiteDisposition::Released),
        other => panic!("unknown exit spelling {other}"),
    };
    ExitObservation {
        parameters: vec![None],
        returned: ReturnedValue::None,
        out_slots: vec![Some(value)],
        caller_containment: BTreeMap::new(),
        pending_replacements: BTreeMap::new(),
        derived_base_touched: false,
        selected: None,
        returned_definitely_null: false,
        acquired_local_site: false,
    }
}

/// `QCore.OutSlotRewriteAfterOwnTest.rewriteVectors`: a leaking path fails
/// the fully-`Safe` check before any mode is read; otherwise the mode is
/// `mode` over `out_mode` with an owned run that never held the caller's
/// object.
#[test]
fn the_rewrite_vectors_hold() {
    for (name, exits, leaked, expected) in REWRITE_VECTORS {
        let observations = exits
            .iter()
            .map(|spelling| exit(spelling))
            .collect::<Vec<_>>();
        let held = vec![false; observations.len()];
        let read = (!leaked)
            .then(|| {
                crate::legacy_summary::keep_or_deliver::mode(
                    crate::legacy_summary::out_mode(0, &observations),
                    &held,
                )
            })
            .flatten()
            .map(|(null_only, nullable)| match (null_only, nullable) {
                (false, false) => "keep-out",
                (false, true) => "keep-out-nullable",
                (true, false) => "null-only-out",
                (true, true) => "null-only-out-nullable",
            });
        assert_eq!(read, *expected, "{name}");
    }
}

fn tokens(text: &str) -> Vec<Token> {
    text.split_whitespace()
        .map(|text| Token {
            text: text.to_owned(),
            line: 1,
            separated_sign: false,
            offset: None,
        })
        .collect()
}

fn operands(text: &str) -> Option<Vec<String>> {
    let tokens = tokens(text);
    top_level_operands(&tokens).map(|(operands, _)| {
        operands
            .iter()
            .map(|operand| {
                operand
                    .iter()
                    .map(|token| token.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    })
}

#[test]
fn the_operands_are_the_top_level_chain() {
    assert_eq!(
        operands("! * out && ! err"),
        Some(vec!["! * out".to_owned(), "! err".to_owned()])
    );
    assert_eq!(
        operands("( ! * out & & ! err )"),
        Some(vec!["! * out".to_owned(), "! err".to_owned()])
    );
    assert_eq!(
        operands("( a && b ) || ! * out"),
        Some(vec!["( a && b )".to_owned(), "! * out".to_owned()])
    );
    // No top-level connective, a conditional or a comma: not this rule's.
    assert_eq!(operands("! * out"), None);
    assert_eq!(
        operands("( ! * out && a )"),
        Some(vec!["! * out".to_owned(), "a".to_owned()])
    );
    assert_eq!(operands("a ? ! * out : b && c"), None);
    assert_eq!(operands("a , ! * out && b"), None);
    assert_eq!(operands("! * out &&"), None);
    let mixed = tokens("! * out && a || b");
    assert_eq!(
        top_level_operands(&mixed).map(|(_, all_and)| all_and),
        Some(false)
    );
    let split = tokens("! * out & & a");
    assert_eq!(
        top_level_operands(&split).map(|(_, all_and)| all_and),
        Some(true)
    );
}
