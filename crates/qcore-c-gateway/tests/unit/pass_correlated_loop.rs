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

//! Card FQ-28 (rule 11aa): the pure decisions, bound to
//! `QCore.PassCorrelatedLoop` through `pass_correlated_loop.vectors.json`.

use super::*;
use crate::decision_vectors;

const EARLIER: [&str; 7] = [
    "present",
    "previous_live",
    "previous_held",
    "previous_unresolved",
    "older_live",
    "older_held",
    "older_unresolved",
];

fn earlier(row: &decision_vectors::VectorRow) -> Earlier {
    let [
        present,
        previous_live,
        previous_held,
        previous_unresolved,
        older_live,
        older_held,
        older_unresolved,
    ] = EARLIER.map(|name| row.bool(name));
    Earlier {
        present,
        previous_live,
        previous_held,
        previous_unresolved,
        older_live,
        older_held,
        older_unresolved,
    }
}

#[test]
fn decision_vectors_hold() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/pass_correlated_loop.vectors.json"
    ));
    let mut harness = file.harness();
    let rows = harness.assert_table(
        "uncorrelated",
        |row| uncorrelated(earlier(row), row.bool("current_live"), row.bool("guarded")),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 16);
    let rows = harness.assert_table(
        "refuses",
        |row| refuses(earlier(row), row.bool("current_live"), row.bool("guarded")),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 16);
    let rows = harness.assert_table(
        "guarded",
        |row| {
            guarded(Premises {
                header: row.bool("header"),
                protected: row.bool("protected"),
                unwritten: row.bool("unwritten"),
                outermost: row.bool("outermost"),
                body_admits: row.bool("body_admits"),
                first_pass_arm: row.bool("first_pass_arm"),
                no_inner_loop: row.bool("no_inner_loop"),
            })
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 9);
    harness.finish();
}

/// Off the premises the rule is rule 11a's decision, on every input.
#[test]
fn an_unguarded_site_is_rule_11a() {
    for bits in 0u16..256 {
        let bit = |n: u16| bits & (1 << n) != 0;
        let current_live = bit(7);
        let earlier = Earlier {
            present: bit(0),
            previous_live: bit(1),
            previous_held: bit(2),
            previous_unresolved: bit(3),
            older_live: bit(4),
            older_held: bit(5),
            older_unresolved: bit(6),
        };
        assert_eq!(
            refuses(earlier, current_live, false),
            decide(earlier) == Step::ShiftRefused
        );
        assert!(!uncorrelated(earlier, current_live, false));
        if decide(earlier) == Step::ShiftRefused {
            assert!(
                refuses(earlier, current_live, true) && !uncorrelated(earlier, current_live, true)
            );
        }
    }
}

fn split(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

#[test]
fn the_header_reader() {
    let header = |init: &str, condition: &str, increment: &str| {
        pass_header(&split(init), &split(condition), &split(increment))
    };
    assert_eq!(
        header("pass = 0", "pass < 2", "pass + +").as_deref(),
        Some("pass")
    );
    assert_eq!(
        header("int i = 0", "i < 127", "+ + i").as_deref(),
        Some("i")
    );
    // A bound past 127, a name bound, a non-zero start, another step.
    assert_eq!(header("i = 0", "i < 128", "i + +"), None);
    assert_eq!(header("i = 0", "i < n", "i + +"), None);
    assert_eq!(header("i = 1", "i < 2", "i + +"), None);
    assert_eq!(header("i = 0", "i < 2", "i - -"), None);
    assert_eq!(header("i = 0", "i <= 2", "i + +"), None);
}

#[test]
fn the_first_pass_test_reader() {
    for condition in [
        "pass = = 0",
        "0 = = pass",
        "! pass",
        "( pass = = 0 )",
        "( ( ! pass ) )",
    ] {
        assert!(first_pass_test(&split(condition), "pass"), "{condition}");
    }
    for condition in [
        "pass = = 1",
        "pass ! = 0",
        "pass = = 0 & & n",
        "other = = 0",
        "pass < 1",
        "( pass ) = = ( 0 )",
        "pass",
    ] {
        assert!(!first_pass_test(&split(condition), "pass"), "{condition}");
    }
}

#[test]
fn the_body_reader() {
    assert!(body_admits(&split(
        "{ int pass ; for ( pass = 0 ; pass < 2 ; pass + + ) { } }"
    )));
    for spelling in ["goto", "setjmp", "longjmp", "volatile", "asm", "__asm__"] {
        assert!(
            !body_admits(&split(&format!("{{ {spelling} ; }}"))),
            "{spelling}"
        );
    }
}
