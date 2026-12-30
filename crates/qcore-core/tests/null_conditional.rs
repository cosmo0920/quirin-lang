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

//! Card OTEL-PROTO-NULL-CONDITIONAL-READING (gateway rule 93): the Rust
//! decisions of `qcore_core::null_conditional` against the shared vectors of
//! `proof/QCore/NullConditional.lean` (`memberVectors`, `elementVectors`,
//! `dischargeVectors`), read from the Lean text so neither side can change
//! alone, plus the Rust-only controls of the facts' join and invalidation.

use qcore_core::null_conditional::{
    Fact, Facts, Field, Form, Mark, Why, array_base, bytes_data_reading,
    converted_index_nonnegative, discharged, element_reading, join_marks, key_names_variable,
    member_reading,
};

const LEAN: &str = include_str!("../../../proof/QCore/NullConditional.lean");

fn lean_rows(header: &str) -> Vec<Vec<String>> {
    let start = LEAN.find(header).expect("the Lean vector list") + header.len();
    let body = &LEAN[start..];
    let end = body.find("\n]").expect("the list's end");
    body[..end]
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('('))
        .map(|line| {
            line.trim_end_matches(',')
                .trim_start_matches('(')
                .trim_end_matches(')')
                .split(", ")
                .map(str::to_owned)
                .collect()
        })
        .collect()
}

fn key(n: u8) -> String {
    format!("k{n}")
}

fn mark_of(code: &str) -> Option<Mark> {
    match code {
        "1" => Some(Mark::Message),
        "2" => Some(Mark::Array { count: key(9) }),
        _ => None,
    }
}

fn array_of(code: &str) -> Option<Mark> {
    match code {
        "1" => Some(Mark::Message),
        "2" => Some(Mark::Array { count: key(1) }),
        _ => None,
    }
}

fn why_of(code: &str) -> Option<Why> {
    match code {
        "some .present" => Some(Why::Present),
        "some .array" => Some(Why::Array),
        "some .selected" => Some(Why::Selected),
        "some .element" => Some(Why::Element),
        "some .string" => Some(Why::String),
        "some .bytesData" => Some(Why::BytesData),
        "none" => None,
        other => panic!("unknown Lean reason {other}"),
    }
}

#[test]
fn member_readings_match_the_lean_vectors() {
    let rows = lean_rows("def memberVectors : List (Nat × Nat × Nat × Option Why × Nat) := [");
    assert_eq!(rows.len(), 17);
    for row in rows {
        let field = match row[1].as_str() {
            "0" => Field::Singular,
            "1" => Field::Repeated { count: key(1) },
            "2" => Field::Member {
                case: key(2),
                number: 7,
            },
            "4" => Field::String,
            "5" => Field::StringMember {
                case: key(2),
                number: 7,
            },
            "6" => Field::Bytes { len: key(1) },
            "7" => Field::BytesMember {
                case: key(2),
                number: 7,
                len: key(1),
            },
            _ => Field::Other,
        };
        let mut facts = Facts::new();
        match row[2].as_str() {
            "1" => facts.add(Fact::Present { member: key(5) }, true),
            "2" => facts.add(Fact::Positive { count: key(1) }, false),
            "3" => facts.add(
                Fact::Case {
                    case: key(2),
                    number: 7,
                },
                true,
            ),
            "4" => facts.add(
                Fact::Case {
                    case: key(2),
                    number: 8,
                },
                true,
            ),
            _ => {}
        }
        let reading = member_reading(mark_of(&row[0]).as_ref(), &field, &key(5), &facts);
        let mark = match row[4].as_str() {
            "1" => Some(Mark::Message),
            "2" => Some(Mark::Array { count: key(1) }),
            "3" => Some(Mark::Bytes { len: key(1) }),
            _ => None,
        };
        assert_eq!(reading.non_null, why_of(&row[3]), "{row:?}");
        assert_eq!(reading.mark, mark, "{row:?}");
    }
}

#[test]
fn bytes_data_readings_match_the_lean_vectors() {
    let rows = lean_rows("def bytesDataVectors : List (Nat × Nat × Bool) := [");
    assert_eq!(rows.len(), 7);
    for row in rows {
        let mark = match row[0].as_str() {
            "1" => Some(Mark::Message),
            "2" => Some(Mark::Array { count: key(1) }),
            "3" => Some(Mark::Bytes { len: key(1) }),
            _ => None,
        };
        let mut facts = Facts::new();
        match row[1].as_str() {
            "1" => facts.add(Fact::Positive { count: key(1) }, true),
            "2" => facts.add(
                Fact::Below {
                    index: key(3),
                    count: key(1),
                },
                false,
            ),
            "3" => facts.add(Fact::Positive { count: key(2) }, true),
            _ => {}
        }
        let reading = bytes_data_reading(mark.as_ref(), &facts);
        assert_eq!(
            reading.non_null == Some(Why::BytesData),
            row[2] == "true",
            "{row:?}"
        );
        assert_eq!(reading.mark, None, "{row:?}");
    }
}

#[test]
fn element_readings_match_the_lean_vectors() {
    let rows = lean_rows("def elementVectors : List (Nat × Nat × Bool × Bool) := [");
    assert_eq!(rows.len(), 6);
    for row in rows {
        let mut facts = Facts::new();
        match row[1].as_str() {
            "1" => facts.add(
                Fact::Below {
                    index: key(3),
                    count: key(1),
                },
                false,
            ),
            "2" => facts.add(
                Fact::Below {
                    index: key(4),
                    count: key(1),
                },
                false,
            ),
            "3" => facts.add(Fact::Positive { count: key(1) }, false),
            _ => {}
        }
        let array = array_of(&row[0]);
        let element = element_reading(array.as_ref(), &key(3), &facts);
        assert_eq!(
            element.non_null == Some(Why::Element),
            row[2] == "true",
            "{row:?}"
        );
        assert_eq!(
            array_base(array.as_ref(), &facts),
            row[3] == "true",
            "{row:?}"
        );
        if element.non_null.is_some() {
            assert_eq!(element.mark, Some(Mark::Message));
        }
    }
}

#[test]
fn discharges_match_the_lean_vectors() {
    let rows = lean_rows("def dischargeVectors : List (Nat × Nat × Bool × Nat × Bool) := [");
    assert_eq!(rows.len(), 9);
    for row in rows {
        let form = match row[0].as_str() {
            "1" => Form::Array { count: 1 },
            _ => Form::Message,
        };
        let count = match row[3].as_str() {
            "1" => Some(key(1)),
            "2" => Some(key(2)),
            _ => None,
        };
        assert_eq!(
            discharged(
                &form,
                array_of(&row[1]).as_ref(),
                row[2] == "true",
                count.as_deref()
            ),
            row[4] == "true",
            "{row:?}"
        );
    }
}

#[test]
fn the_join_keeps_only_the_facts_on_both_paths() {
    let below = Fact::Below {
        index: "s:1".into(),
        count: "t:2^.n_x".into(),
    };
    let case = Fact::Case {
        case: "t:2^.x_case".into(),
        number: 5,
    };
    let mut a = Facts::new();
    a.add(below.clone(), true);
    a.add(case.clone(), true);
    let mut b = Facts::new();
    b.add(below.clone(), false);
    let joined = a.join(&b);
    assert!(joined.holds(&below));
    assert!(!joined.holds(&case));
    // Persistent only when both paths carried it persistent.
    assert_eq!(joined.iter().collect::<Vec<_>>(), vec![(&below, false)]);
    assert_eq!(
        join_marks(Some(&Mark::Message), Some(&Mark::Message)),
        Some(Mark::Message)
    );
    assert_eq!(
        join_marks(
            Some(&Mark::Message),
            Some(&Mark::Array {
                count: "s:1".into()
            })
        ),
        None
    );
    assert_eq!(join_marks(Some(&Mark::Message), None), None);
}

#[test]
fn a_write_forgets_exactly_the_facts_it_may_change() {
    let on_variables = Fact::Below {
        index: "s:1".into(),
        count: "s:2".into(),
    };
    let in_memory = Fact::Below {
        index: "s:1".into(),
        count: "t:3^.n_x".into(),
    };
    let persistent = Fact::Case {
        case: "t:3^.x_case".into(),
        number: 1,
    };
    let element_path = Fact::Positive {
        count: "t:3[s:4]^.n_y".into(),
    };
    let all = || {
        let mut facts = Facts::new();
        facts.add(on_variables.clone(), false);
        facts.add(in_memory.clone(), false);
        facts.add(persistent.clone(), true);
        facts.add(element_path.clone(), true);
        facts
    };
    // A call or memory store: variable facts and persistent ones survive.
    let mut facts = all();
    facts.write_memory();
    assert!(facts.holds(&on_variables) && facts.holds(&persistent) && facts.holds(&element_path));
    assert!(!facts.holds(&in_memory));
    // A store into a protocol record: only the variable facts survive.
    let mut facts = all();
    facts.forget_protocol();
    assert_eq!(facts.iter().count(), 1);
    assert!(facts.holds(&on_variables));
    // A write to the index variable `s:1`, the base `t:3` or the element
    // index `s:4`.
    let mut facts = all();
    facts.write_variable("s:1");
    assert!(!facts.holds(&on_variables) && !facts.holds(&in_memory));
    assert!(facts.holds(&persistent));
    let mut facts = all();
    facts.write_variable("t:3");
    assert!(facts.holds(&on_variables) && !facts.holds(&persistent) && !facts.holds(&element_path));
    let mut facts = all();
    facts.write_variable("s:4");
    assert!(!facts.holds(&element_path) && facts.holds(&persistent));
    // A name is matched whole: `s:1` is not `s:12`.
    assert!(!key_names_variable("s:12", "s:1"));
    assert!(!key_names_variable("t:3[s:12]^.n", "s:1"));
    assert!(key_names_variable("t:3[s:1]^.n", "s:1"));
}

#[test]
fn an_unmarked_value_reads_nothing_and_a_signed_index_needs_the_conversion() {
    let mut facts = Facts::new();
    facts.add(
        Fact::Case {
            case: "k".into(),
            number: 1,
        },
        true,
    );
    let field = Field::Member {
        case: "k".into(),
        number: 1,
    };
    assert_eq!(member_reading(None, &field, "m", &facts).mark, None);
    assert_eq!(member_reading(None, &field, "m", &facts).non_null, None);
    assert!(converted_index_nonnegative(false, false));
    assert!(converted_index_nonnegative(true, true));
    assert!(!converted_index_nonnegative(true, false));
}
