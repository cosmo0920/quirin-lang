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

//! `check_discipline` against the enumeration of `task_mutex_interleaving`,
//! which shares no code with it, and one control for each premise. The rows
//! decided by Lean too are `tests/task_mutex_discipline_vectors.rs`.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::task_mutex_interleaving::{Reached, for_each_interleaving};
use crate::task_mutex_share::check_task_mutex_share;

/// One event, in the short notation the tables below use: `L t m g` a lock,
/// `O`/`C`/`N` open, close and close unchanged, `U` an unlock, `R`/`W t b g`
/// a reach (guard 0 for none), `A`/`D b` acquire and drop, `P`/`X m b`
/// protect and unprotect, `E`/`Q s` enter and exit, `S c s b.m...` a creation,
/// `F c` a completion, `J c` a join.
fn event(text: &str) -> ComposedEvent {
    let mut words = text.split_whitespace();
    let kind = words.next().unwrap();
    let rest: Vec<&str> = words.collect();
    let n = |at: usize| -> u32 { rest[at].parse().unwrap() };
    let guard = |at: usize| (n(at) != 0).then(|| n(at));
    match kind {
        "A" => ComposedEvent::Acquire { buffer: n(0) },
        "D" => ComposedEvent::Drop {
            task: 0,
            buffer: n(0),
        },
        "P" => ComposedEvent::Protect {
            task: 0,
            mutex: n(0),
            buffer: n(1),
            invariant: n(0),
        },
        "X" => ComposedEvent::Unprotect {
            task: 0,
            mutex: n(0),
        },
        "E" => ComposedEvent::EnterScope {
            task: 0,
            scope: n(0),
        },
        "Q" => ComposedEvent::ExitScope {
            task: 0,
            scope: n(0),
        },
        "S" => ComposedEvent::Spawn {
            parent: 0,
            child: n(0),
            scope: n(1),
            shares: rest[2..]
                .iter()
                .map(|share| {
                    let (buffer, mutex) = share.split_once('.').unwrap();
                    MutexShare {
                        buffer: buffer.parse().unwrap(),
                        mutex: mutex.parse().unwrap(),
                    }
                })
                .collect(),
        },
        "F" => ComposedEvent::Complete { child: n(0) },
        "J" => ComposedEvent::Join {
            parent: 0,
            child: n(0),
        },
        "L" => ComposedEvent::Lock {
            task: n(0),
            mutex: n(1),
            guard: n(2),
        },
        "U" => ComposedEvent::Unlock {
            task: n(0),
            guard: n(1),
        },
        "O" => ComposedEvent::OpenInvariant {
            task: n(0),
            guard: n(1),
        },
        "C" => ComposedEvent::CloseInvariant {
            task: n(0),
            guard: n(1),
            witness: InvariantWitness::Declared { invariant: n(2) },
        },
        "N" => ComposedEvent::CloseInvariant {
            task: n(0),
            guard: n(1),
            witness: InvariantWitness::NoWriteOccurred,
        },
        "R" | "W" => ComposedEvent::Access {
            task: n(0),
            buffer: n(1),
            access: if kind == "R" {
                BufferAccess::Read
            } else {
                BufferAccess::Write
            },
            guard: guard(2),
        },
        other => panic!("unknown event {other}"),
    }
}

fn path(text: &str) -> Vec<ComposedEvent> {
    text.split(';')
        .map(str::trim)
        .filter(|event| !event.is_empty())
        .map(event)
        .collect()
}

/// What the enumeration says of a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Orders {
    /// Every order ends and is admitted.
    Admitted,
    /// Some order is refused, or stuck.
    Refused,
    /// The first `bound` orders are admitted and there are more, so the
    /// enumeration does not decide the path.
    Many,
}

fn orders(path: &[ComposedEvent], bound: usize) -> Orders {
    let mut seen = 0;
    match for_each_interleaving(path, |order, reached| {
        if reached == Reached::Stuck || check_task_mutex_share(order).is_err() {
            return Err(Orders::Refused);
        }
        if seen == bound {
            return Err(Orders::Many);
        }
        seen += 1;
        Ok(())
    }) {
        Ok(()) => Orders::Admitted,
        Err(stopped) => stopped,
    }
}

/// The family: one or two generations; one to three children, each with its
/// sections and the generations it shares; the creator's own sections; two
/// orders of the joins; and an unprotected Buffer the creator reaches beside
/// them, inside and outside a section.
fn family() -> Vec<String> {
    let shapes = ["R", "ON", "OWC", "RORWCR"];
    let section = |task: u32, mutex: u32, guard: u32, shape: &str| -> String {
        let mut text = format!("L {task} {mutex} {guard};");
        for act in shape.chars() {
            text += &match act {
                'R' | 'W' => format!("{act} {task} {mutex} {guard};"),
                'C' => format!("C {task} {guard} {mutex};"),
                _ => format!("{act} {task} {guard};"),
            };
        }
        text + &format!("U {task} {guard};")
    };
    // The generation and shape of each of a child's sections.
    let bodies: Vec<Vec<(u32, &str)>> = {
        let mut bodies = vec![vec![]];
        for mutex in 1..=2 {
            for shape in shapes {
                bodies.push(vec![(mutex, shape)]);
            }
        }
        bodies.push(vec![(1, "OWC"), (1, "R")]);
        bodies.push(vec![(1, "R"), (2, "OWC")]);
        bodies
    };
    let mut children: Vec<Vec<Vec<(u32, &str)>>> = Vec::new();
    for first in &bodies {
        children.push(vec![first.clone()]);
        for second in &bodies[..5] {
            children.push(vec![first.clone(), second.clone()]);
        }
    }
    children.push(vec![vec![(1, "R")]; 3]);
    let owns: [&[(u32, &str)]; 4] = [&[], &[(1, "R")], &[(2, "OWC")], &[(1, "OWC"), (2, "R")]];
    let mut all = Vec::new();
    for bodies in &children {
        for own in owns {
            for reversed in [false, true] {
                let mut guard = 0;
                let mut next = || {
                    guard += 1;
                    guard
                };
                let mut text = String::from("A 1; P 1 1; A 2; P 2 2; A 3; E 1;");
                for (at, body) in bodies.iter().enumerate() {
                    let child = at as u32 + 1;
                    text += &format!("S {child} 1 1.1 2.2;");
                    for (mutex, shape) in body {
                        text += &section(child, *mutex, next(), shape);
                    }
                    text += &format!("F {child};");
                }
                for (mutex, shape) in own {
                    let text_of = section(0, *mutex, next(), shape);
                    // Inside the section, after its lock.
                    text += &text_of.replacen(';', "; W 0 3 0;", 1);
                }
                text += "R 0 3 0;";
                let mut joins: Vec<usize> = (1..=bodies.len()).collect();
                if reversed {
                    joins.reverse();
                }
                for child in joins {
                    text += &format!("J {child};");
                }
                text += "Q 1; X 2; X 1; D 3; D 2; D 1;";
                all.push(text);
            }
        }
    }
    all
}

/// On the family the two agree wherever the enumeration decides, and where it
/// stops at its bound no order it saw is refused.
#[test]
fn the_discipline_agrees_with_the_enumeration_on_the_family() {
    let mut verdicts: BTreeMap<Orders, usize> = BTreeMap::new();
    for text in family() {
        let path = path(&text);
        assert_eq!(check_discipline(&path), Ok(()), "{text}");
        let orders = orders(&path, 300);
        assert_ne!(orders, Orders::Refused, "{text}");
        *verdicts.entry(orders).or_default() += 1;
    }
    // Decided in full, and left at the bound.
    let expected = BTreeMap::from([(Orders::Admitted, 87), (Orders::Many, 449)]);
    assert_eq!(verdicts, expected);
}

/// Every path one edit away from a small program of the family. The
/// discipline admits none that the enumeration refuses, and refuses few that
/// it admits, each for a premise that the enumeration does not need. The
/// enumeration decides every one of them.
#[test]
fn an_edited_path_is_admitted_only_when_every_order_is() {
    let bases = [
        "A 1; P 1 1; E 1; S 1 1 1.1; L 1 1 1; O 1 1; W 1 1 1; C 1 1 1; U 1 1; F 1; \
         L 0 1 2; R 0 1 2; U 0 2; J 1; Q 1; X 1; D 1;",
        "A 1; P 1 1; A 2; P 2 2; E 1; S 1 1 1.1; L 1 1 1; R 1 1 1; U 1 1; F 1; \
         S 2 1 2.2; L 2 2 2; O 2 2; N 2 2; U 2 2; F 2; J 1; J 2; Q 1; X 2; X 1; D 2; D 1;",
        "A 1; P 1 1; A 2; E 1; E 2; S 1 2 1.1; L 1 1 1; R 1 1 1; U 1 1; F 1; W 0 2 0; J 1; \
         Q 2; L 0 1 3; W 0 2 0; U 0 3; Q 1; X 1; D 1; D 2;",
    ];
    let mut edited: BTreeSet<String> = BTreeSet::new();
    for base in bases {
        let events: Vec<&str> = base
            .split(';')
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .collect();
        let mut keep = |events: Vec<String>| {
            edited.insert(events.join(";"));
        };
        let own = |events: &[&str]| -> Vec<String> {
            events.iter().map(|event| (*event).to_owned()).collect()
        };
        for at in 0..events.len() {
            let mut fewer = own(&events);
            fewer.remove(at);
            keep(fewer);
            for to in 0..events.len() {
                let mut moved = own(&events);
                let event = moved.remove(at);
                moved.insert(to, event);
                keep(moved);
                let mut twice = own(&events);
                twice.insert(to, events[at].to_owned());
                keep(twice);
            }
            // Every number of the event, changed to each small one.
            let words: Vec<&str> = events[at].split(' ').collect();
            for word in 1..words.len() {
                for value in ["0", "1", "2", "3", "1.1", "2.2", "1.2", "2.1"] {
                    if value.contains('.') != words[word].contains('.') {
                        continue;
                    }
                    let mut changed = words.clone();
                    changed[word] = value;
                    let mut other = own(&events);
                    other[at] = changed.join(" ");
                    keep(other);
                }
            }
        }
    }
    let mut table: BTreeMap<(bool, Orders), usize> = BTreeMap::new();
    let mut stricter: BTreeMap<String, usize> = BTreeMap::new();
    for text in &edited {
        let path = path(text);
        let gate = check_discipline(&path);
        let orders = orders(&path, 2_000);
        *table.entry((gate.is_ok(), orders)).or_default() += 1;
        assert!(gate.is_err() || orders == Orders::Admitted, "{text}");
        if let (Err(refusal), Orders::Admitted) = (gate, orders) {
            let rule = format!("{:?}", refusal.rule);
            let name = rule.split([' ', '{']).next().unwrap().to_owned();
            *stricter.entry(name).or_default() += 1;
        }
    }
    let expected = BTreeMap::from([
        ((false, Orders::Admitted), 13),
        ((false, Orders::Refused), 2_383),
        ((true, Orders::Admitted), 228),
    ]);
    assert_eq!(table, expected);
    let expected = [("NestedInSection", 11), ("UndeclaredGeneration", 2)];
    assert_eq!(
        stricter,
        expected
            .map(|(rule, count)| (rule.to_owned(), count))
            .into()
    );
}

/// One path for each premise, refused by it. `Refused` rows are the negative
/// controls: some order of the path is refused by the checkers themselves. An
/// `Admitted` row is one the discipline is stricter on.
#[test]
fn each_premise_refuses_its_own_path() {
    use DisciplineRule as Rule;
    use Orders::{Admitted, Refused};
    let shared = "A 1; P 1 1; E 1; S 1 1 1.1;";
    let end = "F 1; J 1; Q 1; X 1; D 1;";
    let two = "A 1; P 1 1; A 2; P 2 2; E 1; S 1 1 1.1 2.2;";
    let two_end = "F 1; J 1; Q 1; X 2; X 1; D 2; D 1;";
    let rows = [
        // The three controls of the card.
        (
            format!("{shared} R 1 1 0; {end}"),
            Rule::ReachOutsideGuard { buffer: 1 },
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; U 1 1; F 1; X 1; J 1; Q 1; D 1;"),
            Rule::ReleaseBeforeJoin { mutex: 1 },
            Refused,
        ),
        (
            format!("{two} L 1 1 1; R 1 2 1; U 1 1; {two_end}"),
            Rule::GuardOfAnotherGeneration {
                buffer: 2,
                guard: 1,
            },
            Refused,
        ),
        // `QCore.TaskMutexAdmission.undeclaredLock`.
        (
            "A 1; E 1; S 1 1; P 1 1; L 1 1 1; U 1 1; F 1; J 1; X 1; Q 1; D 1;".to_owned(),
            Rule::UndeclaredGeneration { mutex: 1 },
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; U 1 1; L 1 1 1; U 1 1; {end}"),
            Rule::GuardReused { guard: 1 },
            Refused,
        ),
        (
            "A 1; P 1 1; E 1; L 1 1 1; U 1 1; F 1; Q 1; X 1; D 1;".to_owned(),
            Rule::TaskNotCreated,
            Refused,
        ),
        (
            "A 1; L 0 1 1; U 0 1; D 1;".to_owned(),
            Rule::GenerationNotLive { mutex: 1 },
            Refused,
        ),
        (
            format!("{two} L 1 1 1; L 1 2 2; U 1 2; U 1 1; {two_end}"),
            Rule::NestedInSection { guard: 1 },
            Admitted,
        ),
        (
            format!("{shared} F 1; L 0 1 1; J 1; U 0 1; Q 1; X 1; D 1;"),
            Rule::NestedInSection { guard: 1 },
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; R 1 1 2; U 1 1; {end}"),
            Rule::NotTheOpenSection { guard: 2 },
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; W 1 1 1; U 1 1; {end}"),
            Rule::WriteWhileClosed { guard: 1 },
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; O 1 1; O 1 1; N 1 1; U 1 1; {end}"),
            Rule::InvariantProtocol { guard: 1 },
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; O 1 1; C 1 1 2; U 1 1; {end}"),
            Rule::InvariantProtocol { guard: 1 },
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; O 1 1; W 1 1 1; N 1 1; U 1 1; {end}"),
            Rule::InvariantProtocol { guard: 1 },
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; O 1 1; U 1 1; {end}"),
            Rule::OpenAtUnlock { guard: 1 },
            Refused,
        ),
        (
            format!("{shared} J 1; Q 1; X 1; D 1;"),
            Rule::Completion,
            Refused,
        ),
        (
            format!("{shared} F 1; L 1 1 1; U 1 1; J 1; Q 1; X 1; D 1;"),
            Rule::Completion,
            Refused,
        ),
        (
            format!("{shared} L 1 1 1; {end}"),
            Rule::SectionNotLeft { guard: 1 },
            Refused,
        ),
        (
            "A 1; P 1 1; L 0 1 1; X 1; D 1;".to_owned(),
            Rule::NestedInSection { guard: 1 },
            Refused,
        ),
        (
            "A 1; P 1 1; L 0 1 1;".to_owned(),
            Rule::SectionNotLeft { guard: 1 },
            Refused,
        ),
        ("A 1; A 1; D 1;".to_owned(), Rule::IdentityReused, Refused),
        (
            "E 1; Q 1; E 1; Q 1;".to_owned(),
            Rule::IdentityReused,
            Refused,
        ),
        (
            "A 1; P 1 1; X 1; P 1 1; X 1; D 1;".to_owned(),
            Rule::IdentityReused,
            Refused,
        ),
        (
            "E 1; S 1 1; F 1; J 1; S 1 1; J 1; Q 1;".to_owned(),
            Rule::IdentityReused,
            Refused,
        ),
        (
            "E 1; E 2; Q 1; Q 2;".to_owned(),
            Rule::ScopeOrder { scope: 1 },
            Refused,
        ),
        (
            "E 1; E 2; S 1 1; F 1; J 1; Q 2; Q 1;".to_owned(),
            Rule::ScopeOrder { scope: 1 },
            Refused,
        ),
        (
            "E 1; S 1 1; F 1; Q 1; J 1;".to_owned(),
            Rule::ExitBeforeJoin { scope: 1 },
            Refused,
        ),
        (
            "R 0 1 0;".to_owned(),
            Rule::NoCustody { buffer: 1 },
            Refused,
        ),
        (
            "A 1; P 1 1; R 0 1 0; X 1; D 1;".to_owned(),
            Rule::BufferProtected { buffer: 1 },
            Refused,
        ),
        (
            "A 1; P 1 1; P 2 1; X 2; X 1; D 1;".to_owned(),
            Rule::BufferProtected { buffer: 1 },
            Refused,
        ),
        (
            "A 1; P 1 1; D 1; X 1;".to_owned(),
            Rule::BufferProtected { buffer: 1 },
            Refused,
        ),
        (
            "A 1; P 1 1; E 1; S 1 1 1.1 1.1; F 1; J 1; Q 1; X 1; D 1;".to_owned(),
            Rule::DuplicateShare { buffer: 1 },
            Refused,
        ),
        (
            "A 1; P 1 1; E 1; S 1 1 1.2; F 1; J 1; Q 1; X 1; D 1;".to_owned(),
            Rule::ShareNotLive {
                share: MutexShare {
                    buffer: 1,
                    mutex: 2,
                },
            },
            Refused,
        ),
        (
            "X 1;".to_owned(),
            Rule::GenerationNotLive { mutex: 1 },
            Refused,
        ),
        ("F 0;".to_owned(), Rule::CreatorCompletes, Refused),
        ("E 1;".to_owned(), Rule::Unreleased, Refused),
        ("A 1;".to_owned(), Rule::Unreleased, Refused),
        ("A 1; P 1 1;".to_owned(), Rule::Unreleased, Refused),
    ];
    for (text, rule, expected) in rows {
        let path = path(&text);
        let refusal = check_discipline(&path).expect_err(&text);
        assert_eq!(refusal.rule, rule, "{text}");
        assert_eq!(orders(&path, 2_000), expected, "{text}");
    }
    // A join of no child: no order performs it.
    let refusal = check_discipline(&path("E 1; J 1; Q 1;")).unwrap_err();
    assert_eq!(refusal.rule, Rule::NoSuchChild { child: 1 });
    // A child that allocates or creates: only the creator's events name it.
    let mut other = path("E 1; S 1 1; E 2; Q 2; F 1; J 1; Q 1;");
    for index in [2, 3] {
        if let ComposedEvent::EnterScope { task, .. } | ComposedEvent::ExitScope { task, .. } =
            &mut other[index]
        {
            *task = 1;
        }
    }
    let refusal = check_discipline(&other).unwrap_err();
    assert_eq!(
        refusal,
        DisciplineRefusal {
            event: Some(2),
            task: 1,
            rule: Rule::ChildEvent
        }
    );
}
