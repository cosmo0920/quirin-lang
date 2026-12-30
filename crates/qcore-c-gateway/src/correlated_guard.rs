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

//! Card **CB-2** (gateway rule 11qc): an acquisition guarded by a condition
//! that a later test of the same unchanged operands repeats.
//!
//! Route G joins the states of an `if`'s two arms, so after
//!
//! ```c
//! nb = NULL;
//! if (resize == FLB_TRUE && count > 0) { nb = flb_calloc(...); ... }   // A
//! if (resize == FLB_TRUE) { ...; state->buf = nb; }                    // B
//! return 0;
//! ```
//!
//! the state at `B` holds `nb`'s identity as possibly live and its false edge
//! carries that identity to `return 0`, where it is reported leaking. No
//! execution takes that edge with the identity acquired: the acquisition ran
//! only on `A`'s true edge, where `resize == FLB_TRUE` held, and nothing
//! between `A` and `B` can change `resize`, so `B` decides true on every
//! execution that acquired it.
//!
//! This module decides the premises of that argument; the flow half
//! (`legacy_c::correlated_guard_route`) removes the identities on `B`'s false
//! edge. Every premise is positive; anything this reader does not recognise
//! leaves the edge as it was (no refinement), never a refinement on a guess.
//!
//! * **G1 (pure conjunction).** `A`'s and `B`'s conditions are each a
//!   conjunction (top-level `&&`) of *atoms*, and an atom's tokens are only
//!   operand names, integer literals, parentheses, `!` and the comparison
//!   operators `==`, `!=`, `<`, `<=`, `>`, `>=` ([`read_conjuncts`]). No
//!   call, member, subscript, dereference, assignment, increment, comma,
//!   cast or arithmetic: evaluating an atom reads the operands' values and
//!   nothing else, and is defined for every value.
//! * **G2 (operands are slots).** Every operand is an automatic local or a
//!   formal of the body that no `&` reaches, is not `static`, and names no
//!   file-scope object (the caller passes the body's `frame_protected`
//!   names), so no lvalue but the name itself designates it and no callee
//!   can write it.
//! * **G3 (entailment).** Every conjunct of `B` is, token for token, a
//!   conjunct of `A` ([`entails`]). So `A` true implies `B` true over the same
//!   operand values; equivalently `B` false implies `A` false.
//! * **G4 (unchanged operands).** No operand of `B` occurs in a write
//!   position anywhere from `A`'s `if` to `B`'s closing parenthesis (the
//!   caller's over-approximating write reader).
//! * **G5 (once, in order).** `A` and `B` are statements of the function
//!   body's outermost block, `A` before `B`, and the body has no `goto`, no
//!   `setjmp`-family call, no `volatile`, no `__block` and no `asm`
//!   ([`body_admits`]). Then each of `A` and `B` runs at most once per call,
//!   and everything that runs between them is text between them.
//! * **G6 (acquired only under `A`).** On the finished CFG, every node that
//!   produces the identity is reachable from the entry only through `A`'s
//!   true edge, and neither `A` nor `B` lies on a cycle ([`prunable_sites`]).
//!   The identity is no caller-held site.
//!
//! Under G1–G6 no execution reaching `B`'s false edge acquired the identity,
//! so dropping it from that edge's state removes only states no execution
//! has. `QCore.CorrelatedGuard` proves the path argument and that a declined
//! premise leaves the edge's state unchanged.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// One atom: its token texts, exactly as the condition spells them.
pub type Atom = Vec<String>;

/// Why a condition, a body or a pair was declined. Declining keeps the edge
/// exactly as it was; none of these is a diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Decline {
    /// The condition is empty or a conjunct is empty.
    EmptyConjunct,
    /// A run of `&` that is not exactly `&&` at the top level, or a `|`.
    NotAConjunction,
    /// An atom holds a token outside G1's alphabet.
    ImpureAtom,
    /// An atom names a name that is not a frame-protected slot (G2).
    UnprotectedOperand,
    /// An operand is followed by `(` (a call) or the atom holds an
    /// assignment run.
    CallOrAssignment,
    /// The body spells `goto`, a `setjmp`-family name, `volatile`,
    /// `__block` or `asm` (G5).
    BodyShape,
    /// Some conjunct of `B` is not a conjunct of `A` (G3).
    NotEntailed,
    /// An operand of `B` may be written between `A` and `B` (G4).
    OperandWritten,
    /// `A` or `B` lies on a CFG cycle (G6).
    OnCycle,
}

impl Decline {
    /// Stable spelling, for parity records and tests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EmptyConjunct => "cg-empty-conjunct",
            Self::NotAConjunction => "cg-not-a-conjunction",
            Self::ImpureAtom => "cg-impure-atom",
            Self::UnprotectedOperand => "cg-unprotected-operand",
            Self::CallOrAssignment => "cg-call-or-assignment",
            Self::BodyShape => "cg-body-shape",
            Self::NotEntailed => "cg-not-entailed",
            Self::OperandWritten => "cg-operand-written",
            Self::OnCycle => "cg-on-cycle",
        }
    }
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// An integer literal: decimal, octal or hexadecimal digits with an optional
/// `u`/`l` suffix run. A floating or character literal is not one.
fn is_integer_literal(text: &str) -> bool {
    let body = text.trim_end_matches(['u', 'U', 'l', 'L']);
    if body.is_empty() {
        return false;
    }
    if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        return !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    body.chars().all(|c| c.is_ascii_digit())
}

/// G1 and G2: the conjuncts of `condition` (the tokens between the `if`'s
/// parentheses, one token per punctuation character as the importer lexes
/// them, so `&&` is `&` `&` and `==` is `=` `=`).
///
/// # Errors
///
/// The [`Decline`] of the first premise that does not hold.
pub fn read_conjuncts(
    condition: &[&str],
    protected: &BTreeSet<String>,
) -> Result<Vec<Atom>, Decline> {
    let mut conjuncts = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let mut depth = 0_usize;
    let mut index = 0;
    while index < condition.len() {
        let token = condition[index];
        match token {
            "(" => depth += 1,
            ")" => depth = depth.checked_sub(1).ok_or(Decline::ImpureAtom)?,
            "&" => {
                let run = condition[index..]
                    .iter()
                    .take_while(|text| **text == "&")
                    .count();
                if run != 2 || depth != 0 {
                    return Err(Decline::NotAConjunction);
                }
                conjuncts.push(read_atom(&current, protected)?);
                current.clear();
                index += 2;
                continue;
            }
            "|" => return Err(Decline::NotAConjunction),
            _ => {}
        }
        current.push(token);
        index += 1;
    }
    if depth != 0 {
        return Err(Decline::ImpureAtom);
    }
    conjuncts.push(read_atom(&current, protected)?);
    Ok(conjuncts)
}

fn read_atom(tokens: &[&str], protected: &BTreeSet<String>) -> Result<Atom, Decline> {
    if tokens.is_empty() {
        return Err(Decline::EmptyConjunct);
    }
    let operator = |text: &str| matches!(text, "=" | "!" | "<" | ">");
    let mut index = 0;
    while index < tokens.len() {
        match tokens[index] {
            "(" | ")" => index += 1,
            text if operator(text) => {
                let end = (index..tokens.len())
                    .find(|at| !operator(tokens[*at]))
                    .unwrap_or(tokens.len());
                read_operator_run(&tokens[index..end])?;
                index = end;
            }
            text if is_integer_literal(text) => index += 1,
            text if is_identifier(text) => {
                if tokens.get(index + 1) == Some(&"(") {
                    return Err(Decline::CallOrAssignment);
                }
                if !protected.contains(text) {
                    return Err(Decline::UnprotectedOperand);
                }
                index += 1;
            }
            _ => return Err(Decline::ImpureAtom),
        }
    }
    Ok(tokens.iter().map(|text| (*text).to_owned()).collect())
}

/// One maximal run of `=`, `!`, `<`, `>` tokens, read left to right the way
/// C's maximal munch forms its operators: at most one comparison (`==`, `!=`,
/// `<=`, `>=`, `<`, `>`), then any number of `!`. A lone `=` is an
/// assignment; a second comparison in one run is a shift or a compound
/// assignment (`<<`, `<<=`), outside the alphabet.
fn read_operator_run(run: &[&str]) -> Result<(), Decline> {
    let mut index = 0;
    let mut compared = false;
    while index < run.len() {
        let pair = run.get(index..index + 2);
        if matches!(pair, Some(["=" | "!" | "<" | ">", "="])) {
            if compared {
                return Err(Decline::ImpureAtom);
            }
            compared = true;
            index += 2;
            continue;
        }
        match run[index] {
            "!" => {}
            "<" | ">" if !compared => compared = true,
            "<" | ">" => return Err(Decline::ImpureAtom),
            _ => return Err(Decline::CallOrAssignment),
        }
        index += 1;
    }
    Ok(())
}

/// The operand names of a set of atoms.
#[must_use]
pub fn operands(atoms: &[Atom]) -> BTreeSet<String> {
    atoms
        .iter()
        .flatten()
        .filter(|text| is_identifier(text))
        .cloned()
        .collect()
}

/// G3: every conjunct of `second` is a conjunct of `first`.
#[must_use]
pub fn entails(first: &[Atom], second: &[Atom]) -> bool {
    !second.is_empty() && second.iter().all(|atom| first.contains(atom))
}

/// The names whose spelling in a body declines G5.
pub const BODY_SHAPE_NAMES: &[&str] = &[
    "goto",
    "setjmp",
    "_setjmp",
    "__setjmp",
    "sigsetjmp",
    "__sigsetjmp",
    "__builtin_setjmp",
    "longjmp",
    "_longjmp",
    "siglongjmp",
    "__builtin_longjmp",
    "volatile",
    "__volatile",
    "__volatile__",
    "__block",
    "asm",
    "__asm",
    "__asm__",
];

/// G5's body half: the body (and its declarator, which the caller includes)
/// spells none of [`BODY_SHAPE_NAMES`].
#[must_use]
pub fn body_admits(tokens: &[&str]) -> bool {
    !tokens.iter().any(|text| BODY_SHAPE_NAMES.contains(text))
}

/// G6 over a CFG given as successor lists: the sites that no execution
/// reaching `second`'s false edge (edge 1) acquired, given that `first`'s
/// true edge is `first_true_edge` (`0` or `1`).
///
/// A site qualifies when it has at least one producer, every producer is
/// unreachable from `entry` once `(first, first_true_edge)` is removed, and
/// it is not in `excluded` (the caller-held sites). `None` when `first` or
/// `second` lies on a cycle, either is not a two-way branch, or
/// `first_true_edge >= 2`.
#[must_use]
pub fn prunable_sites(
    successors: &[Vec<usize>],
    produced: &[Vec<usize>],
    entry: usize,
    first: usize,
    first_true_edge: usize,
    second: usize,
    excluded: &BTreeSet<usize>,
) -> Option<BTreeSet<usize>> {
    let two_way = |node: usize| successors.get(node).is_some_and(|edges| edges.len() == 2);
    if !two_way(first) || !two_way(second) || first == second || first_true_edge >= 2 {
        return None;
    }
    if on_cycle(successors, first) || on_cycle(successors, second) {
        return None;
    }
    let avoiding = reachable(successors, entry, Some((first, first_true_edge)));
    let mut producers: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (node, sites) in produced.iter().enumerate() {
        for &site in sites {
            producers.entry(site).or_default().push(node);
        }
    }
    Some(
        producers
            .into_iter()
            .filter(|(site, nodes)| {
                !excluded.contains(site) && nodes.iter().all(|node| !avoiding.contains(node))
            })
            .map(|(site, _)| site)
            .collect(),
    )
}

/// One successor of a desugared condition's node (card
/// CB2-PLANNED-GUARD-NODES): the condition's true exit, its false exit, or
/// another node of the same plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanEdge {
    True,
    False,
    Node(usize),
}

/// Card **CB2-PLANNED-GUARD-NODES** / **CB2-PLANNED-NEGATED-DECIDER**
/// (rule 11qc amended): how a desugared `if` condition (rule 5h's plan, one
/// node per leaf) stands for the whole test in G6 and in the false-edge
/// refinement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedGuard {
    /// The node whose [`Self::decider_true_edge`] is the plan's only edge to
    /// the true exit: an execution takes it exactly when the condition holds
    /// (G6's cut, as the first test).
    pub decider: usize,
    /// Which successor edge of [`Self::decider`] (`0` or `1`) reaches the
    /// true exit. The other edge (`1 - decider_true_edge`) is the false exit.
    pub decider_true_edge: usize,
    /// Every node whose edge 1 is the false exit: an execution takes one only
    /// when the condition fails (the refined edges, as the second test).
    pub false_edges: Vec<usize>,
}

/// The plan's [`PlannedGuard`], or `None` (the `if` is no guard).
///
/// `plan` lists each node as `(decides, successors)`, where `decides` says
/// the node is a leaf decision that writes and produces nothing (a
/// `BranchOnNull` or a `NoOp`). `Some` exactly when every node decides and
/// is two-way, the condition's true exit is the target of exactly one edge
/// `(decider, edge)` of the whole plan (`edge` in `0..2`), and the decider's
/// other edge (`1 - edge`) is the false exit. `QCore.CorrelatedGuard` proves
/// the two readings over rule 5h's desugaring
/// (`the_decider_true_edge_is_the_true_exit`,
/// `a_false_exit_edge_is_a_false_exit`) and binds this function by
/// `plannedVectors` (`rule_11qc_planned_vectors_hold`).
#[must_use]
pub fn planned_guard(plan: &[(bool, Vec<PlanEdge>)]) -> Option<PlannedGuard> {
    if plan
        .iter()
        .any(|(decides, successors)| !decides || successors.len() != 2)
    {
        return None;
    }
    let mut true_edges = plan.iter().enumerate().flat_map(|(node, (_, successors))| {
        successors
            .iter()
            .enumerate()
            .filter(|(_, target)| **target == PlanEdge::True)
            .map(move |(edge, _)| (node, edge))
    });
    let (decider, decider_true_edge) = true_edges.next()?;
    if true_edges.next().is_some() || plan[decider].1[1 - decider_true_edge] != PlanEdge::False {
        return None;
    }
    let false_edges = plan
        .iter()
        .enumerate()
        .filter(|(_, (_, successors))| successors[1] == PlanEdge::False)
        .map(|(node, _)| node)
        .collect();
    Some(PlannedGuard {
        decider,
        decider_true_edge,
        false_edges,
    })
}

/// The nodes reachable from `start`, never taking `cut` (`(node, edge)`).
fn reachable(
    successors: &[Vec<usize>],
    start: usize,
    cut: Option<(usize, usize)>,
) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::from([start]);
    while let Some(node) = queue.pop_front() {
        if !seen.insert(node) {
            continue;
        }
        for (edge, &next) in successors.get(node).into_iter().flatten().enumerate() {
            if cut == Some((node, edge)) {
                continue;
            }
            queue.push_back(next);
        }
    }
    seen
}

/// Whether `node` reaches itself through at least one edge.
fn on_cycle(successors: &[Vec<usize>], node: usize) -> bool {
    successors
        .get(node)
        .into_iter()
        .flatten()
        .any(|&next| reachable(successors, next, None).contains(&node))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    fn split(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    #[test]
    fn the_measured_conditions_read_and_entail() {
        let protected = names(&["resize", "count"]);
        let first = read_conjuncts(&split("resize = = 1 & & count > 0"), &protected).unwrap();
        let second = read_conjuncts(&split("resize = = 1"), &protected).unwrap();
        assert_eq!(first.len(), 2);
        assert!(entails(&first, &second));
        assert!(!entails(&second, &first));
        assert_eq!(operands(&second), names(&["resize"]));
    }

    #[test]
    fn impure_or_unprotected_atoms_decline() {
        let protected = names(&["a", "b"]);
        for (text, decline) in [
            ("a = 1", Decline::CallOrAssignment),
            ("f ( a )", Decline::CallOrAssignment),
            ("a ( )", Decline::CallOrAssignment),
            ("a | | b", Decline::NotAConjunction),
            ("a & b", Decline::NotAConjunction),
            ("a & & & b", Decline::NotAConjunction),
            ("a + 1", Decline::ImpureAtom),
            ("a - > n", Decline::ImpureAtom),
            ("* a", Decline::ImpureAtom),
            ("a [ 0 ]", Decline::ImpureAtom),
            ("a < < 1", Decline::ImpureAtom),
            ("c = = 1", Decline::UnprotectedOperand),
            ("a & &", Decline::EmptyConjunct),
            ("( a & & b )", Decline::NotAConjunction),
        ] {
            assert_eq!(
                read_conjuncts(&split(text), &protected),
                Err(decline),
                "{text}"
            );
        }
        for text in ["a ! = 0", "a < = b", "a > = 0x10u", "! a", "( a = = 1 )"] {
            assert!(read_conjuncts(&split(text), &protected).is_ok(), "{text}");
        }
    }

    /// `QCore.CorrelatedGuard.runVectors`: every pinned operator run reads
    /// (or declines) as the Lean `readRun` decides it.
    #[test]
    fn rule_11qc_run_vectors_hold() {
        const LEAN: &str = include_str!("../../../proof/QCore/CorrelatedGuard.lean");
        let body = LEAN.split("def runVectors : ").nth(1).expect("runVectors");
        let body = &body[..body.find("\n]").expect("end")];
        let rows = body
            .split("\n  (\"")
            .skip(1)
            .map(|row| {
                let spelling = row.split('"').next().expect("spelling").to_owned();
                let reads = row.trim_end().trim_end_matches(',').ends_with("true)");
                (spelling, reads)
            })
            .collect::<Vec<_>>();
        assert!(rows.len() >= 16, "{rows:?}");
        for (spelling, reads) in rows {
            assert_eq!(
                read_operator_run(&split(&spelling)).is_ok(),
                reads,
                "{spelling}"
            );
        }
    }

    /// One value of a Lean `plannedVectors` row: a natural or a list.
    #[derive(Debug)]
    enum Value {
        Nat(usize),
        List(Vec<Value>),
    }

    /// Parse `[…]` lists of naturals (the only syntax the rows use).
    fn parse_value(text: &[u8], at: &mut usize) -> Value {
        while text[*at] == b' ' {
            *at += 1;
        }
        if text[*at] == b'[' {
            *at += 1;
            let mut items = Vec::new();
            loop {
                while text[*at] == b' ' || text[*at] == b',' {
                    *at += 1;
                }
                if text[*at] == b']' {
                    *at += 1;
                    return Value::List(items);
                }
                items.push(parse_value(text, at));
            }
        }
        let start = *at;
        while text[*at].is_ascii_digit() {
            *at += 1;
        }
        Value::Nat(
            std::str::from_utf8(&text[start..*at])
                .expect("utf-8")
                .parse()
                .expect("a natural"),
        )
    }

    fn nats(value: &Value) -> Vec<usize> {
        match value {
            Value::List(items) => items
                .iter()
                .map(|item| match item {
                    Value::Nat(n) => *n,
                    Value::List(_) => panic!("a natural"),
                })
                .collect(),
            Value::Nat(_) => panic!("a list"),
        }
    }

    /// `QCore.CorrelatedGuard.plannedVectors`: every pinned plan selects (or
    /// declines) as the Lean `plannedGuard` decides it. Encoding: a node is
    /// `[decides, edge, …]` (`1` decides), an edge `0` is the true exit, `1`
    /// the false exit, `k + 2` node `k`; an expected `[]` declines and
    /// `d :: true_edge :: false_edges` is the guard.
    #[test]
    fn rule_11qc_planned_vectors_hold() {
        const LEAN: &str = include_str!("../../../proof/QCore/CorrelatedGuard.lean");
        let body = LEAN
            .split("def plannedVectors : ")
            .nth(1)
            .expect("plannedVectors");
        let body = &body[..body.find("\n]").expect("end")];
        let rows = body
            .split("\n  (")
            .skip(1)
            .map(|row| {
                let bytes = row.as_bytes();
                let mut at = 0;
                let plan = parse_value(bytes, &mut at);
                while bytes[at] == b',' || bytes[at] == b' ' {
                    at += 1;
                }
                let expected = nats(&parse_value(bytes, &mut at));
                let Value::List(nodes) = plan else {
                    panic!("a plan")
                };
                let plan = nodes
                    .iter()
                    .map(|node| {
                        let node = nats(node);
                        let edges = node[1..]
                            .iter()
                            .map(|&edge| match edge {
                                0 => PlanEdge::True,
                                1 => PlanEdge::False,
                                k => PlanEdge::Node(k - 2),
                            })
                            .collect();
                        (node[0] == 1, edges)
                    })
                    .collect::<Vec<_>>();
                (plan, expected)
            })
            .collect::<Vec<_>>();
        assert!(rows.len() >= 14, "{rows:?}");
        for (plan, expected) in rows {
            let measured = planned_guard(&plan).map(|guard| {
                [guard.decider, guard.decider_true_edge]
                    .into_iter()
                    .chain(guard.false_edges)
                    .collect::<Vec<_>>()
            });
            assert_eq!(measured.unwrap_or_default(), expected, "{plan:?}");
        }
    }

    #[test]
    fn the_probe_and_negated_group_plans_are_guards_and_a_call_is_not() {
        use PlanEdge::{False, Node, True};
        // `flag == 1 && !nb`: node 0 is `!nb` (true exit, false exit), node 1
        // is `flag == 1` (node 0, false exit), as rule 5h assembles it.
        let probe = [(true, vec![True, False]), (true, vec![Node(0), False])];
        assert_eq!(
            planned_guard(&probe),
            Some(PlannedGuard {
                decider: 0,
                decider_true_edge: 0,
                false_edges: vec![0, 1],
            })
        );
        // `flag == 1 && !(nb != 0)`: the negated group reaches the true exit
        // on its edge 1, and its edge 0 is the false exit; only node 1 has
        // edge 1 as the false exit.
        let negated = [(true, vec![False, True]), (true, vec![Node(0), False])];
        assert_eq!(
            planned_guard(&negated),
            Some(PlannedGuard {
                decider: 0,
                decider_true_edge: 1,
                false_edges: vec![1],
            })
        );
        // A call node in the plan declines.
        let call = [(true, vec![True, False]), (false, vec![Node(0), False])];
        assert_eq!(planned_guard(&call), None);
    }

    #[test]
    fn body_shape_declines() {
        assert!(body_admits(&split("if ( a ) { x = 1 ; }")));
        for name in ["goto", "setjmp", "volatile", "__block", "asm"] {
            assert!(!body_admits(&[name]));
        }
    }

    /// 0: A (true 1, false 3); 1: acquire site 7; 2: null exit; 3: B (true 4,
    /// false 5); 4: store; 5: exit.
    fn diamond() -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
        let successors = vec![vec![1, 3], vec![3, 2], vec![], vec![4, 5], vec![5], vec![]];
        let mut produced = vec![Vec::new(); 6];
        produced[1] = vec![7];
        (successors, produced)
    }

    #[test]
    fn a_site_acquired_only_under_the_first_test_is_prunable() {
        let (successors, produced) = diamond();
        let sites = prunable_sites(&successors, &produced, 0, 0, 0, 3, &BTreeSet::new()).unwrap();
        assert_eq!(sites, BTreeSet::from([7]));
        // Caller-held sites never qualify.
        let sites =
            prunable_sites(&successors, &produced, 0, 0, 0, 3, &BTreeSet::from([7])).unwrap();
        assert!(sites.is_empty());
        // An out-of-range true-edge index declines fail-closed.
        assert_eq!(
            prunable_sites(&successors, &produced, 0, 0, 2, 3, &BTreeSet::new()),
            None
        );
    }

    #[test]
    fn a_site_acquired_only_under_edge_1_of_the_first_test_is_prunable() {
        let (mut successors, produced) = diamond();
        // Flip A's edges so edge 1 is the true exit (node 1) and edge 0 is
        // the false exit (node 3).
        successors[0] = vec![3, 1];
        let sites = prunable_sites(&successors, &produced, 0, 0, 1, 3, &BTreeSet::new()).unwrap();
        assert_eq!(sites, BTreeSet::from([7]));
        // Cutting the wrong edge (edge 0) does not hide node 1's producer.
        let wrong = prunable_sites(&successors, &produced, 0, 0, 0, 3, &BTreeSet::new()).unwrap();
        assert!(wrong.is_empty());
    }

    #[test]
    fn a_second_producer_outside_the_guard_keeps_the_site() {
        let (successors, mut produced) = diamond();
        produced[0] = vec![7];
        let sites = prunable_sites(&successors, &produced, 0, 0, 0, 3, &BTreeSet::new()).unwrap();
        assert!(sites.is_empty());
    }

    #[test]
    fn a_cycle_through_either_test_declines() {
        let (mut successors, produced) = diamond();
        successors[4] = vec![0];
        assert_eq!(
            prunable_sites(&successors, &produced, 0, 0, 0, 3, &BTreeSet::new()),
            None
        );
    }
}
