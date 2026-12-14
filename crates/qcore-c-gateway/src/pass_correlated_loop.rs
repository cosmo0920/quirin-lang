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

//! Card **FQ-28** (`PASS-CORRELATED-LOOP-ALLOCATION`, gateway rule 11aa): a
//! re-acquisition that only a counted loop's first pass can run is named as
//! an uncorrelated re-acquisition, never reported as a leak.
//!
//! Rule 11a ([`crate::loop_generations`]) shifts a site's generations when
//! its node runs again while the site is mentioned. The flow does not relate
//! a test on a loop counter to the pass, so in
//! `for (pass = 0; pass < 2; pass++) { … if (pass == 0) safe = alloc(); }`
//! (librdkafka `rd_kafka_sasl_safe_string`) the abstract second pass
//! re-acquires the site over a live earlier generation that only a local
//! binding holds, rule 11a shifts without refusing, and the overwritten
//! binding reports the earlier generation leaking. In C the test is true on
//! the first pass only, so the second acquisition and its leak do not exist.
//!
//! This module decides two things, both pure:
//!
//! * [`guarded`]: the premises under which an acquisition site runs at most
//!   once per call: the loop header is `V = 0; V < N; V++` (or `++V`) with
//!   `N` an integer literal no greater than [`MAX_LITERAL_BOUND`] (so `V + 1`
//!   is representable in every integer type and `V` never returns to `0`);
//!   `V` is a frame-protected name the loop body never writes; the loop is
//!   not inside another loop and the function body spells no `goto`,
//!   `setjmp`/`longjmp` family name, `volatile` or `asm`
//!   ([`body_admits`]); the site is produced in the true arm of a test that
//!   is exactly `V == 0`, `0 == V` or `!V` ([`first_pass_test`]), with no
//!   loop between the counted loop and the test, nor between the test and
//!   the acquisition.
//! * [`uncorrelated`]: a guarded re-acquisition with a possibly-live earlier
//!   generation (the current one it shifts, the previous one or the older
//!   summary) that rule 11a's own decision does not already refuse. The
//!   route reports it as the refusal [`PASS_UNCORRELATED`] (path-poisoning,
//!   `Unsupported`), and rule 42 withdraws the earlier generation's leak
//!   under it.
//!
//! The rule only refuses: it never removes an identity, never discharges an
//! obligation and never moves a verdict to `Safe` ([`refuses`] contains rule
//! 11a's refusal and is monotone, `QCore.PassCorrelatedLoop`). A correlation
//! that would bound the allocation to one pass, and so let the flow follow
//! the one object precisely, is follow-up `LOOP-GENERATION-COUNTER-CORRELATION`.

use crate::indexed_collection::{BoundSpelling, counted_header};
use crate::loop_generations::{Earlier, Step, decide};

/// The largest literal bound admitted: `V < 127` keeps `V + 1 <= 127`,
/// representable in `signed char` and every wider integer type, so the
/// increment never wraps `V` back to `0`.
pub(crate) const MAX_LITERAL_BOUND: u64 = 127;

/// The refusal an uncorrelated first-pass re-acquisition reports.
pub(crate) const PASS_UNCORRELATED: &str = "loop re-acquisition: only the counted loop's first \
                                            pass runs the acquisition, and the passes are not \
                                            correlated";

/// The loop index of a first-pass loop header `V = 0; V < N; V++` with a
/// literal `N <= MAX_LITERAL_BOUND`, from the clauses' token texts.
pub(crate) fn pass_header(init: &[&str], condition: &[&str], increment: &[&str]) -> Option<String> {
    match counted_header(init, condition, increment)? {
        (index, BoundSpelling::Literal(bound)) if bound <= MAX_LITERAL_BOUND => Some(index),
        _ => None,
    }
}

/// Whether `condition` is exactly a first-pass test of `index`: `V == 0`,
/// `0 == V` or `!V`, possibly parenthesised as a whole.
pub(crate) fn first_pass_test(condition: &[&str], index: &str) -> bool {
    let mut condition = condition;
    while let ["(", inner @ .., ")"] = condition {
        if !balanced(inner) {
            break;
        }
        condition = inner;
    }
    matches!(condition, [name, "=", "=", "0"] | ["0", "=", "=", name] | ["!", name] if *name == index)
}

fn balanced(tokens: &[&str]) -> bool {
    let mut depth = 0usize;
    for token in tokens {
        match *token {
            "(" => depth += 1,
            ")" => match depth.checked_sub(1) {
                Some(next) => depth = next,
                None => return false,
            },
            _ => {}
        }
    }
    depth == 0
}

/// Whether the function body (its token texts) admits the rule: no `goto`
/// (a jump could re-enter the loop from its start), no `setjmp`/`longjmp`
/// family name, no `volatile` and no `asm` spelling.
pub(crate) fn body_admits(body: &[&str]) -> bool {
    !body.iter().any(|text| {
        matches!(
            *text,
            "goto"
                | "setjmp"
                | "_setjmp"
                | "sigsetjmp"
                | "__sigsetjmp"
                | "longjmp"
                | "_longjmp"
                | "siglongjmp"
                | "__builtin_setjmp"
                | "__builtin_longjmp"
                | "volatile"
                | "__volatile"
                | "__volatile__"
                | "asm"
                | "__asm"
                | "__asm__"
        )
    })
}

/// The premises of one acquisition site (see the module comment).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Premises {
    /// The loop header is a first-pass header ([`pass_header`]).
    pub(crate) header: bool,
    /// The index is frame-protected: no `&V`, not `static`, not file scope.
    pub(crate) protected: bool,
    /// The loop body never writes the index.
    pub(crate) unwritten: bool,
    /// The loop lies inside no other loop.
    pub(crate) outermost: bool,
    /// The function body admits the rule ([`body_admits`]).
    pub(crate) body_admits: bool,
    /// The site is produced in the true arm of a first-pass test of the
    /// index ([`first_pass_test`]).
    pub(crate) first_pass_arm: bool,
    /// No loop lies between the counted loop and the site's node.
    pub(crate) no_inner_loop: bool,
}

/// Every premise holds.
pub(crate) const fn guarded(premises: Premises) -> bool {
    premises.header
        && premises.protected
        && premises.unwritten
        && premises.outermost
        && premises.body_admits
        && premises.first_pass_arm
        && premises.no_inner_loop
}

/// A guarded re-acquisition with a possibly-live earlier generation (the
/// current one the node is about to shift to previous, `current_live`, or the
/// previous one or the older summary) that rule 11a's own decision does not
/// refuse: reported as [`PASS_UNCORRELATED`].
pub(crate) const fn uncorrelated(earlier: Earlier, current_live: bool, guarded: bool) -> bool {
    guarded
        && earlier.present
        && (current_live || earlier.previous_live || earlier.older_live)
        && !matches!(decide(earlier), Step::ShiftRefused)
}

/// Whether the re-acquisition is refused at all, under rule 11a or this rule:
/// rule 11a's refusal, or [`uncorrelated`].
pub(crate) const fn refuses(earlier: Earlier, current_live: bool, guarded: bool) -> bool {
    matches!(decide(earlier), Step::ShiftRefused) || uncorrelated(earlier, current_live, guarded)
}

#[cfg(test)]
#[path = "../tests/unit/pass_correlated_loop.rs"]
mod tests;
