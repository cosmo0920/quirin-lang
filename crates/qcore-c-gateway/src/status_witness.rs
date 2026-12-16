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

//! Card **SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS** (gateway rule 11rb):
//! which value the source review's C04.13 out-slot discharge may read as the
//! call's result.
//!
//! The must-initialize walk in `index_extent/source_observations.rs` records
//! `r = f(..., &x, ...)` for a callee with a return-code disposition and, on a
//! branch edge testing `r`, removes `x` from the missing set when the selected
//! class gives `x` a `resource_out` mode. That is sound only while `r` still
//! holds the value `f` returned. The walk forgets the status at every write
//! it reads (an assignment, compound assignment or increment naming `r`, `&r`
//! handed to a call), so the value can change unseen only through a write it
//! does not read:
//!
//! - another activation or the environment: a `static` (or other
//!   non-automatic) object, or a `volatile` one;
//! - a store through a pointer: an object whose address is taken;
//! - a later pass of a loop: the walk reads a loop body once, from the
//!   incoming state, so a status recorded before the loop reaches the body
//!   although a statement of the body rewrites `r` before the next pass.
//!
//! [`admitted`] keeps the witnesses no unseen write reaches: an automatic,
//! non-`volatile` local of the function whose address is never taken.
//! [`survives_loop_entry`] drops, on loop entry, a status whose witness the
//! loop (condition, increment or body) may write. A result tested where the
//! call stands (`f(...) == K`, `(r = f(...)) == K`) is its own witness.
//! [`edge_reads`] composes the three. Model: `QCore.SourceReviewStatusWitness`,
//! bound by `tests/vectors/status_witness.vectors.json`.
//!
//! Card **SOURCE-REVIEW-GUARD-WITNESS-ALIAS** applies the same witness to the
//! walk's correlated guards: [`guard_admitted`] and [`guard_reads`].

/// How the tested variable is declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WitnessDecl {
    /// A local `VarDecl` of the function with no storage class.
    pub automatic: bool,
    /// Its type is `volatile`-qualified.
    pub volatile: bool,
    /// The function takes its address (`&r`, `&r.f`, anywhere in the body).
    pub address_taken: bool,
}

/// Only an automatic, non-`volatile`, never-address-taken local is written
/// solely by the statements the walk reads.
#[must_use]
pub fn admitted(decl: WitnessDecl) -> bool {
    decl.automatic && !decl.volatile && !decl.address_taken
}

/// A status recorded before a loop survives entry only when nothing in the
/// loop may write its witness.
#[must_use]
pub fn survives_loop_entry(written_in_loop: bool) -> bool {
    !written_in_loop
}

/// Whether a branch edge reads the call status: the call tested where it
/// stands, or a named witness that is [`admitted`] and whose status survived
/// every enclosing loop's entry.
#[must_use]
pub fn edge_reads(direct: bool, decl: WitnessDecl, recorded_before_writing_loop: bool) -> bool {
    direct || (admitted(decl) && survives_loop_entry(recorded_before_writing_loop))
}

/// Card **SOURCE-REVIEW-GUARD-WITNESS-ALIAS** (rule 11rb, clause 3): the
/// walk's correlated guard (`if (g) x = 1; … if (g) use(x);`) reads the
/// guard's object twice and is sound only while that object keeps the value
/// the first test saw. The object of `g` or `g.f` is the variable `g`'s own
/// storage, protected exactly when `g` is [`admitted`] (a parameter is an
/// automatic object too); a path through `->` reaches a pointee the function
/// does not own, which any callee or aliasing store may rewrite.
#[must_use]
pub fn guard_admitted(decl: WitnessDecl, through_pointer: bool) -> bool {
    admitted(decl) && !through_pointer
}

/// Whether a later edge may read a recorded guard: [`guard_admitted`], and
/// not dropped on entry to an enclosing loop that may write its base.
#[must_use]
pub fn guard_reads(decl: WitnessDecl, through_pointer: bool, written_in_loop: bool) -> bool {
    guard_admitted(decl, through_pointer) && survives_loop_entry(written_in_loop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision_vectors;

    /// `QCore.SourceReviewStatusWitness.edgeReadsArgs`, bound through
    /// `tests/vectors/status_witness.vectors.json`.
    #[test]
    fn decision_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/status_witness.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "edge_reads",
            |row| {
                edge_reads(
                    row.bool("direct"),
                    WitnessDecl {
                        automatic: row.bool("automatic"),
                        volatile: row.bool("volatile"),
                        address_taken: row.bool("address_taken"),
                    },
                    row.bool("loop_written"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 32);
        let rows = harness.assert_table(
            "guard_reads",
            |row| {
                guard_reads(
                    WitnessDecl {
                        automatic: row.bool("automatic"),
                        volatile: row.bool("volatile"),
                        address_taken: row.bool("address_taken"),
                    },
                    row.bool("through_pointer"),
                    row.bool("loop_written"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 32);
        harness.finish();
    }

    #[test]
    fn only_a_protected_direct_unrewritten_guard_is_read() {
        let local = WitnessDecl {
            automatic: true,
            volatile: false,
            address_taken: false,
        };
        assert!(guard_reads(local, false, false));
        assert!(!guard_reads(local, true, false));
        assert!(!guard_reads(local, false, true));
        for decl in [
            WitnessDecl {
                automatic: false,
                ..local
            },
            WitnessDecl {
                volatile: true,
                ..local
            },
            WitnessDecl {
                address_taken: true,
                ..local
            },
        ] {
            assert!(!guard_admitted(decl, false));
            assert!(!guard_reads(decl, false, false));
        }
    }

    #[test]
    fn only_a_protected_unrewritten_local_is_read() {
        let local = WitnessDecl {
            automatic: true,
            volatile: false,
            address_taken: false,
        };
        assert!(edge_reads(false, local, false));
        assert!(!edge_reads(false, local, true));
        for decl in [
            WitnessDecl {
                automatic: false,
                ..local
            },
            WitnessDecl {
                volatile: true,
                ..local
            },
            WitnessDecl {
                address_taken: true,
                ..local
            },
        ] {
            assert!(!admitted(decl));
            assert!(!edge_reads(false, decl, false));
            assert!(edge_reads(true, decl, true));
        }
    }
}
