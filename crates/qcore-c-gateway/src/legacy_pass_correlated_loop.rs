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

//! Card **FQ-28** (gateway rule 11aa): the parser half of
//! [`crate::pass_correlated_loop`].
//!
//! Acquisition sites are numbered by the parser in source order
//! (`Parser::next_site`), so the sites a statement produces are the range the
//! counter advanced over while it was parsed. [`PassLoops`] keeps, while one
//! function body is parsed:
//!
//! * the loop depth, raised around every loop body ([`Parser::parse_loop_body`]);
//!   a range of sites produced inside a loop that is itself inside a loop is
//!   recorded as *nested*;
//! * the index of the outermost counted loop whose header is a first-pass
//!   header, while its body is parsed;
//! * the tentative site ranges of the true arms of that loop's first-pass
//!   tests at depth 1 ([`Parser::note_pass_test`]);
//! * the admitted sites: when the loop's body is parsed and never writes the
//!   index, its tentative ranges minus every nested range
//!   ([`Parser::leave_pass_loop`]).
//!
//! The admitted sites travel on [`super::LegacyCfg::pass_guarded_sites`];
//! rule 11a's shift ([`super::loop_generations_route::shift`]) reads them.

use std::collections::BTreeSet;
use std::ops::Range;

use super::{Parser, Token, may_write_names};
use crate::pass_correlated_loop::{Premises, body_admits, first_pass_test, guarded, pass_header};

/// The parser's state for rule 11aa (see the module comment).
#[derive(Debug, Default)]
pub(super) struct PassLoops {
    depth: usize,
    active: Option<String>,
    tentative: Vec<Range<usize>>,
    nested: Vec<Range<usize>>,
    /// The sites the premises admit.
    pub(super) guarded: BTreeSet<usize>,
    /// Memo of [`body_admits`] over the function body.
    admits: Option<bool>,
}

/// What [`Parser::enter_pass_loop`] saved, for [`Parser::leave_pass_loop`].
pub(super) struct PassFrame {
    saved: Option<String>,
    candidate: Option<(String, Premises)>,
    tentative_from: usize,
    body_start: usize,
}

fn texts(tokens: &[Token]) -> Vec<&str> {
    tokens.iter().map(|token| token.text.as_str()).collect()
}

impl Parser<'_> {
    /// Enter one loop body deeper; returns the first site index for
    /// [`Self::end_loop_body`].
    pub(super) fn begin_loop_body(&mut self) -> usize {
        self.pass_loops.depth += 1;
        self.next_site
    }

    /// Leave a loop body entered by [`Self::begin_loop_body`]; a body at
    /// depth two or more records the sites it produced as nested.
    pub(super) fn end_loop_body(&mut self, first: usize) {
        if self.pass_loops.depth >= 2 && self.next_site > first {
            self.pass_loops.nested.push(first..self.next_site);
        }
        self.pass_loops.depth -= 1;
    }

    fn pass_body_admits(&mut self) -> bool {
        if let Some(admits) = self.pass_loops.admits {
            return admits;
        }
        let start = self.owned_out_body_start;
        let admits = super::matching(self.tokens, start, "{", "}")
            .is_some_and(|end| body_admits(&texts(&self.tokens[start..=end])));
        self.pass_loops.admits = Some(admits);
        admits
    }

    /// Before a `for` body is parsed: the loop's index becomes the active
    /// one when the header is a first-pass header over a frame-protected
    /// index, the loop is inside no other loop and the function body admits
    /// the rule; any other loop clears the active index for its body.
    pub(super) fn enter_pass_loop(
        &mut self,
        init: &[Token],
        condition: &[Token],
        increment: &[Token],
    ) -> PassFrame {
        let outermost = self.pass_loops.depth == 0;
        let header = pass_header(&texts(init), &texts(condition), &texts(increment));
        let candidate = match header {
            Some(index) if outermost => {
                let premises = Premises {
                    header: true,
                    protected: self.frame_protected.contains(&index),
                    outermost,
                    body_admits: self.pass_body_admits(),
                    ..Premises::default()
                };
                (premises.protected && premises.body_admits).then_some((index, premises))
            }
            _ => None,
        };
        PassFrame {
            saved: std::mem::replace(
                &mut self.pass_loops.active,
                candidate.as_ref().map(|(index, _)| index.clone()),
            ),
            candidate,
            tentative_from: self.pass_loops.tentative.len(),
            body_start: self.cursor,
        }
    }

    /// After a `for` body is parsed (successfully or not): restore the
    /// enclosing index, and admit each tentative site of the loop whose
    /// premises all hold: the body parsed and never writes the index, and no
    /// loop lies between the counted loop and the site.
    pub(super) fn leave_pass_loop(&mut self, frame: PassFrame, parsed: bool) {
        self.pass_loops.active = frame.saved;
        let tentative = self.pass_loops.tentative.split_off(frame.tentative_from);
        let Some((index, premises)) = frame.candidate else {
            return;
        };
        let body = texts(&self.tokens[frame.body_start..self.cursor.min(self.tokens.len())]);
        let premises = Premises {
            unwritten: parsed && !may_write_names(&body).contains(&index),
            first_pass_arm: true,
            ..premises
        };
        let nested = &self.pass_loops.nested;
        let admitted = tentative
            .into_iter()
            .flatten()
            .filter(|site| {
                guarded(Premises {
                    no_inner_loop: !nested.iter().any(|range| range.contains(site)),
                    ..premises
                })
            })
            .collect::<Vec<_>>();
        self.pass_loops.guarded.extend(admitted);
    }

    /// Whether an `if` condition at hand is a first-pass test of the active
    /// counted loop's index, with no loop between them.
    pub(super) fn is_pass_test(&self, condition: &[Token]) -> bool {
        self.pass_loops.depth == 1
            && self
                .pass_loops
                .active
                .as_deref()
                .is_some_and(|index| first_pass_test(&texts(condition), index))
    }

    /// Record the sites a first-pass test's true arm produced
    /// (`first..next_site`) as tentative for the active loop.
    pub(super) fn note_pass_test(&mut self, first: usize) {
        if self.next_site > first {
            self.pass_loops.tentative.push(first..self.next_site);
        }
    }
}
