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

//! Card **CB-5** (gateway rule 5h, amendment *uncorrelated observations*):
//! a leak that rests on two scalar accessor observations disagreeing is
//! published as a refusal, never as `Unsafe`.
//!
//! # The case
//!
//! Rule 5h's scalar accessor route reads `*F() == K` / `*F() != K` (in this
//! corpus, `errno`: `(*__errno_location ()) == 34`) as a decision that keeps
//! both successors and refines neither. Two observations of the same object
//! are therefore explored independently: the projection never assumes they
//! agree. That is sound for `Safe` (no path is removed), but it means a leak
//! can be reported on a path that takes `*F() != K` before an acquisition and
//! `*F() == K` after it, which C reaches only if something between the two
//! reads stores `K` into `*F()`:
//!
//! ```c
//! errno = 0;
//! n = strtoll(s, &end, 10);
//! v = errno == ERANGE ? NULL : make(n);   /* acquisition on `!= ERANGE` */
//! if (errno == ERANGE) return fail();     /* the reported leak of `v`   */
//! ```
//!
//! No contract in force states which calls write `errno` or with what value
//! (`libc/errno.qv` states the accessor's custody only; C11 7.5p3 lets any
//! library function set it to a nonzero value unless its description says
//! otherwise). Such a path is feasible only under an unproved premise, so it
//! is not the validated reachable violation `Unsafe` requires (hard invariant
//! 2); nor is it infeasible, so the function is not `Safe`. The leak is
//! published as a named refusal: `Unknown`.
//!
//! # The check ([`settle_diagnostics`])
//!
//! A `Leak` reported at line `L` for the acquisition at line `A` is refused
//! when, for one observed pair `(F, K)`:
//!
//! 1. **guarded acquisition**: on every CFG path from the entry to every node
//!    producing a site acquired at `A`, the last thing that touched `*F()` is
//!    an observation's `!= K` edge (a must fact; any other reference to `F`, an
//!    explicit `errno = …` among them, or an `== K` edge resets it);
//! 2. **re-observed exit**: every CFG path from such a node to every reporting
//!    node at `L` (its exits, or every node at `L` when none is an exit) takes
//!    an observation's `== K` edge while that fact still holds, with no other
//!    reference to `F` in between, and at least one such path exists.
//!
//! The check is purely structural over the CFG and the observations the
//! builder recorded (`LegacyCfg::scalar_observations`); it reads no abstract
//! state. It only ever replaces a `Leak` by an `Unsupported` refusal (Unsafe
//! to Unknown, never towards `Safe`), and a leak meeting no pair is kept byte
//! for byte. An observation the builder did not record (another route's plan,
//! a switch dispatch) is not an observation here, so its leak stands.
//!
//! # What it does not decide
//!
//! It does not model an `errno` write-set. A genuine leak whose intervening
//! call is documented to store `K` (`strtol`'s `ERANGE`) between the two
//! observations is refused the same way: `Unknown`, never `Safe`. Recorded
//! as `CUSTODY-BREAKAGE-ERRNO-WRITE-SET`. `QCore.ObservationLeakRefusal`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{LegacyCfg, LegacyDiagnostic, LegacyDiagnosticKind, LegacyInstruction, LegacyNodeId};
use crate::scalar_accessor_condition::Observation;

/// The rule's decision over its three facts, mirrored by
/// `QCore.ObservationLeakRefusal.refuses`: a leak is refused exactly when a
/// path to it exists, every acquisition is guarded, and every path to the
/// report re-observes.
#[must_use]
pub(crate) fn refuses(reaches: bool, guarded: bool, reobserved: bool) -> bool {
    reaches && guarded && reobserved
}

const REFUSAL_PREFIX: &str = "leak of the line ";
const REFUSAL_MID: &str = " acquisition rests on two uncorrelated `";
const REFUSAL_SUFFIX: &str = " is in force (rule 5h)";

/// The refusal a rewritten leak carries.
#[must_use]
pub(crate) fn refusal(acquisition_line: usize, callee: &str, literal: &str) -> String {
    format!(
        "{REFUSAL_PREFIX}{acquisition_line}{REFUSAL_MID}*{callee}()` observations \
         (`!= {literal}` before it, `== {literal}` after it): reachable only if a call \
         between them stores {literal}, and no write-set of `*{callee}()`{REFUSAL_SUFFIX}"
    )
}

/// Map the rule 5h observation-leak refusal's embedded preprocessed acquisition
/// line through `site` for human-readable presentation, matching how `Leak` and
/// other diagnostics present their acquisition coordinate. Returns `None` for
/// any description that is not a rule 5h observation-leak refusal.
#[must_use]
pub(crate) fn present_refusal(
    description: &str,
    site: &impl Fn(usize) -> String,
) -> Option<String> {
    let rest = description.strip_prefix(REFUSAL_PREFIX)?;
    let (digits, tail) = rest.split_once(REFUSAL_MID)?;
    if digits.is_empty()
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || !tail.ends_with(REFUSAL_SUFFIX)
    {
        return None;
    }
    let acquisition_line = digits.parse::<usize>().ok()?;
    Some(format!(
        "leak of the acquisition at {} rests on two uncorrelated `{tail}",
        site(acquisition_line)
    ))
}

/// The must fact about `*F()` that one path carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fact {
    /// Nothing is known about `*F()` against `K`.
    Open,
    /// The last reference to `*F()` was an observation's `!= K` edge.
    Unequal,
    /// After [`Fact::Unequal`], an observation's `== K` edge was taken: the
    /// path needs an unseen store of `K` to be feasible.
    Contradicted,
}

/// One edge's transition, mirrored by `QCore.ObservationLeakRefusal.step`:
/// `observed` is `Some(true)` on an observation's `== K` edge, `Some(false)`
/// on its `!= K` edge, `None` off any observation of the pair. A
/// contradiction is kept; any other reference to `F` opens the fact.
fn transition(touches: bool, observed: Option<bool>, fact: Fact) -> Fact {
    match (fact, touches, observed) {
        (Fact::Contradicted, _, _) => Fact::Contradicted,
        (_, true, _) => Fact::Open,
        (Fact::Unequal, false, Some(true)) => Fact::Contradicted,
        (_, false, Some(true)) => Fact::Open,
        (_, false, Some(false)) => Fact::Unequal,
        (fact, false, None) => fact,
    }
}

/// One observed pair's view of the CFG.
struct Pair<'a> {
    cfg: &'a LegacyCfg,
    callee: &'a str,
    literal: &'a str,
}

impl Pair<'_> {
    /// The observation at `node` when it is this pair's: `Some(equal_edge)`.
    fn equal_edge(&self, node: LegacyNodeId) -> Option<usize> {
        let observation = self.cfg.scalar_observations.get(&node)?;
        let instruction = &self.cfg.nodes.get(node)?.instruction;
        (observation.callee == self.callee
            && observation.literal == self.literal
            && *instruction == LegacyInstruction::NoOp
            && self.cfg.nodes[node].successors.len() == 2
            && observation.equal_edge < 2)
            .then_some(observation.equal_edge)
    }

    /// Whether `node` refers to `F` other than as the read of one of `F`'s
    /// recorded observations: an explicit store (`errno = 0`), an address
    /// taken, a read elsewhere. Every such node resets the fact.
    fn touches(&self, node: LegacyNodeId) -> bool {
        let LegacyInstruction::ContractCall { function, .. } = &self.cfg.nodes[node].instruction
        else {
            return false;
        };
        if function != self.callee {
            return false;
        }
        let successors = &self.cfg.nodes[node].successors;
        !(successors.len() == 1
            && self
                .cfg
                .scalar_observations
                .get(&successors[0])
                .is_some_and(|observation| observation.callee == self.callee))
    }

    /// The fact on edge `edge` out of `node`, entering with `fact`.
    fn step(&self, node: LegacyNodeId, edge: usize, fact: Fact) -> Fact {
        let observed = self.equal_edge(node).map(|equal| edge == equal);
        transition(self.touches(node), observed, fact)
    }

    /// The must fact entering every node from the entry (`Open` there): the
    /// greatest fixed point, `Unequal` only where every path agrees.
    fn entering(&self) -> Vec<Option<Fact>> {
        let count = self.cfg.nodes.len();
        let mut facts: Vec<Option<Fact>> = vec![None; count];
        let mut work = VecDeque::new();
        if self.cfg.entry < count {
            facts[self.cfg.entry] = Some(Fact::Open);
            work.push_back(self.cfg.entry);
        }
        while let Some(node) = work.pop_front() {
            let Some(fact) = facts[node] else { continue };
            for (edge, &next) in self.cfg.nodes[node].successors.iter().enumerate() {
                if next >= count {
                    continue;
                }
                // Before the acquisition a contradiction is just another
                // open fact: only the facts after it are the rule's.
                let out = match self.step(node, edge, fact) {
                    Fact::Contradicted => Fact::Open,
                    other => other,
                };
                let joined = match facts[next] {
                    None => out,
                    Some(previous) if previous == out => continue,
                    Some(_) => Fact::Open,
                };
                if facts[next] != Some(joined) {
                    facts[next] = Some(joined);
                    work.push_back(next);
                }
            }
        }
        facts
    }

    /// The facts with which each reporting node is reached from `start`,
    /// entering `start` with [`Fact::Unequal`]. `None` when no reporting
    /// node is reachable.
    fn reaching(&self, start: LegacyNodeId, reports: &BTreeSet<LegacyNodeId>) -> Option<bool> {
        let count = self.cfg.nodes.len();
        let mut seen = BTreeSet::new();
        let mut work = VecDeque::from([(start, Fact::Unequal)]);
        let mut reached = false;
        let mut all_contradicted = true;
        while let Some((node, fact)) = work.pop_front() {
            if !seen.insert((node, fact)) {
                continue;
            }
            if reports.contains(&node) && node != start {
                reached = true;
                all_contradicted &= fact == Fact::Contradicted;
                continue;
            }
            for (edge, &next) in self.cfg.nodes[node].successors.iter().enumerate() {
                if next < count {
                    work.push_back((next, self.step(node, edge, fact)));
                }
            }
        }
        reached.then_some(all_contradicted)
    }
}

/// The nodes producing a site acquired at `line`.
fn acquisitions(
    cfg: &LegacyCfg,
    acquisition_lines: &BTreeMap<usize, usize>,
    line: usize,
) -> Vec<LegacyNodeId> {
    cfg.nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            super::instruction_produced_sites(&node.instruction)
                .into_iter()
                .any(|site| super::transfer::acquisition_line(acquisition_lines, site) == line)
        })
        .map(|(id, _)| id)
        .collect()
}

/// The nodes a leak reported at `line` may be reported at: its exits, or
/// every node at `line` when none is an exit.
fn reports(cfg: &LegacyCfg, line: usize) -> BTreeSet<LegacyNodeId> {
    let at = |exit: bool| {
        cfg.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.line == line && (!exit || node.is_exit))
            .map(|(id, _)| id)
            .collect::<BTreeSet<_>>()
    };
    let exits = at(true);
    if exits.is_empty() { at(false) } else { exits }
}

/// The observed pair under which the leak `(line, acquisition_line)` is
/// refused, if any.
fn refusing_pair<'a>(
    cfg: &'a LegacyCfg,
    acquisition_lines: &BTreeMap<usize, usize>,
    line: usize,
    acquisition_line: usize,
) -> Option<&'a Observation> {
    let starts = acquisitions(cfg, acquisition_lines, acquisition_line);
    let reports = reports(cfg, line);
    if starts.is_empty() || reports.is_empty() {
        return None;
    }
    let pairs = cfg
        .scalar_observations
        .values()
        .map(|observation| ((&observation.callee, &observation.literal), observation))
        .collect::<BTreeMap<_, _>>();
    pairs.into_values().find(|observation| {
        let pair = Pair {
            cfg,
            callee: &observation.callee,
            literal: &observation.literal,
        };
        let entering = pair.entering();
        let mut reaches = false;
        let mut guarded = true;
        let mut reobserved = true;
        for &start in &starts {
            let Some(outcome) = pair.reaching(start, &reports) else {
                continue;
            };
            reaches = true;
            guarded &= entering[start] == Some(Fact::Unequal);
            reobserved &= outcome;
        }
        refuses(reaches, guarded, reobserved)
    })
}

/// Rule 5h (CB-5): publish every leak that rests on two uncorrelated scalar
/// observations as a refusal naming them. Every other diagnostic is kept.
pub(super) fn settle_diagnostics(
    cfg: &LegacyCfg,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    if cfg.scalar_observations.is_empty() {
        return;
    }
    let rewritten = std::mem::take(diagnostics)
        .into_iter()
        .map(|diagnostic| {
            let LegacyDiagnosticKind::Leak { acquisition_line } = diagnostic.kind else {
                return diagnostic;
            };
            match refusing_pair(cfg, acquisition_lines, diagnostic.line, acquisition_line) {
                Some(observation) => LegacyDiagnostic {
                    function: diagnostic.function,
                    line: diagnostic.line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: refusal(
                            acquisition_line,
                            &observation.callee,
                            &observation.literal,
                        ),
                    },
                },
                None => diagnostic,
            }
        })
        .collect();
    *diagnostics = rewritten;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transition_matches_every_lean_vector() {
        let proof = include_str!("../../../proof/QCore/ObservationLeakRefusal.lean");
        assert!(proof.contains(
            "def stepVectors : List Nat := [0, 1, 2, 1, 1, 2, 0, 2, 2, 0, 0, 2, 0, 0, 2, 0, 0, 2]"
        ));
        let code = |fact| match fact {
            Fact::Open => 0,
            Fact::Unequal => 1,
            Fact::Contradicted => 2,
        };
        let mut measured = Vec::new();
        for touches in [false, true] {
            for observed in [None, Some(false), Some(true)] {
                for fact in [Fact::Open, Fact::Unequal, Fact::Contradicted] {
                    measured.push(code(transition(touches, observed, fact)));
                }
            }
        }
        assert_eq!(
            measured,
            [0, 1, 2, 1, 1, 2, 0, 2, 2, 0, 0, 2, 0, 0, 2, 0, 0, 2]
        );
    }

    #[test]
    fn the_decision_matches_every_lean_vector() {
        let proof = include_str!("../../../proof/QCore/ObservationLeakRefusal.lean");
        assert!(proof.contains(
            "def vectors : List Bool := [false, false, false, false, false, false, false, true]"
        ));
        for bits in 0..8 {
            assert_eq!(
                refuses(bits & 4 != 0, bits & 2 != 0, bits & 1 != 0),
                bits == 7
            );
        }
    }

    #[test]
    fn present_refusal_maps_rule_5h_acquisition_line_and_rejects_others() {
        let raw = refusal(25033, "__errno_location", "34");
        let mapped = present_refusal(&raw, &|line| format!("fts_values.c:{}", line - 23628));
        assert_eq!(
            mapped.as_deref(),
            Some(
                "leak of the acquisition at fts_values.c:1405 rests on two uncorrelated \
                 `*__errno_location()` observations (`!= 34` before it, `== 34` after it): \
                 reachable only if a call between them stores 34, and no write-set of \
                 `*__errno_location()` is in force (rule 5h)"
            )
        );
        // Non-rule-5h unsupported refusal is untouched.
        assert_eq!(
            present_refusal("call to uncontracted function `foo`", &|line| {
                format!("unit.c:{line}")
            }),
            None
        );
        // Malformed line numbers (signed, non-digit, missing suffix) are rejected fail-closed.
        let signed = raw.replacen("25033", "+25033", 1);
        assert_eq!(
            present_refusal(&signed, &|line| format!("u.c:{line}")),
            None
        );
        let non_digit = raw.replacen("25033", "abc", 1);
        assert_eq!(
            present_refusal(&non_digit, &|line| format!("u.c:{line}")),
            None
        );
        let truncated = raw.trim_end_matches(" (rule 5h)");
        assert_eq!(
            present_refusal(truncated, &|line| format!("u.c:{line}")),
            None
        );
    }
}
