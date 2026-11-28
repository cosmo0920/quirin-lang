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

//! Card **FB-LEDGER-LOOP-SITES** (gateway rule 92, amended): a ledger update
//! inside a safe list iteration.
//!
//! Fluent Bit's storage backlog discharges its ledger inside a list loop
//! (`sb_remove_chunk_from_segregated_backlog`, `sb.c:217-246`): the matching
//! element is unlinked, the ledger discharged (or clamped), the element
//! released, and the loop left by `break`. Rule 92 refuses every loop
//! through route T, which reads none. This module reads the loop through
//! route T's region import (`typed_source::list_iteration`): one iteration
//! is a finite set of region paths, each marked as leaving the loop (its
//! `break`) or continuing to the next iteration.
//!
//! The composition, checked by [`check_ledger_iteration`]:
//!
//! * every region path passes rule 92's per-path reading
//!   ([`check_ledger_transitions`]: each write a guarded saturating
//!   transition, paired one-to-one with the list calls on that path, so the
//!   pairing is **per iteration**);
//! * a region path carries at most one transition and at most one unlink,
//!   and an unlink only of the current element (`&E->F`);
//! * a transition (or an unlink) only on a path that **leaves** the loop.
//!
//! A run of the loop is any number of continuing iterations, then at most one
//! leaving iteration (or none: the list ran out). Continuing iterations
//! change neither the ledger nor the list, so the loop's ledger effect is
//! the join of *nothing* and each leaving path's one transition
//! ([`LedgerLoopReading::outcomes`]): zero or one discharge.
//! `QCore.LedgerLoop` proves the at-most-once composition. Nothing is
//! unrolled and no bound on the list's length is assumed.
//!
//! Premises are rule 92's (P-LEDGER-EXCLUSIVE, P-LEDGER-CALLEES,
//! P-LEDGER-ABI, trust boundary 28) and rule 5l's iteration premise that the
//! body does not write the cursors (here checked: the region may not name
//! them at all). Termination is not claimed: a run that never leaves changes
//! nothing.

use serde::Serialize;

use crate::ledger_transition::{
    LEDGER_ADMISSION, LedgerSite, LedgerSpec, LedgerTransition, check_ledger_transitions,
};
use crate::typed_source::list_iteration::{ListIteration, import_list_iteration};
use crate::typed_source::{
    SourceExpression as Expr, SourceImportProfile, SourceOperation as Op, SourceValue,
};

/// Import `function`'s one safe list iteration for rule 92: under
/// [`LEDGER_ADMISSION`], with route T's ordering reading over the getter
/// bodies in `unit` and `bodies` (as `import_ledger_functions`).
pub fn import_ledger_iteration(
    unit: &crate::legacy_c::C11TranslationUnit<'_>,
    source_revision: &str,
    function: &str,
    profile: &SourceImportProfile<'_>,
    bodies: &[&crate::legacy_c::C11TranslationUnit<'_>],
) -> Result<ListIteration, String> {
    import_list_iteration(
        unit,
        source_revision,
        function,
        profile,
        &LEDGER_ADMISSION,
        bodies,
    )
}

/// Rule 92's reading of a list loop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LedgerLoopReading {
    pub function: String,
    pub field: String,
    /// The transitions on the iteration's region paths.
    pub sites: Vec<LedgerSite>,
    /// Per region path: whether it leaves the loop.
    pub exits: Vec<bool>,
    /// The loop's possible ledger effects, deduplicated in path order: no
    /// change, and each leaving path's (at most one) transition.
    pub outcomes: Vec<Vec<LedgerTransition>>,
}

fn refusal(spec: &LedgerSpec<'_>, what: &str) -> String {
    format!("rule 92: ledger `{}` {what}", spec.field)
}

/// `&E->F` (through casts) for the element parameter `element`.
fn current_link(value: &SourceValue, element: usize) -> bool {
    match &value.expression {
        Expr::Cast { value, .. } => current_link(value, element),
        Expr::Unary { operator, value } if operator == "&" => matches!(
            &value.expression,
            Expr::Field { base, .. }
                if base.expression == (Expr::Parameter { index: element })
        ),
        _ => false,
    }
}

/// The composition's decision for one region path: whether it leaves the
/// loop, and how many transitions and unlinks it carries. The table
/// `QCore.LedgerLoop.pathAdmitted` restates (`admit_vectors`).
pub fn path_admitted(leaves: bool, transitions: usize, unlinks: usize) -> Result<(), &'static str> {
    if transitions > 1 || unlinks > 1 {
        return Err("changes more than once in one iteration of a list loop");
    }
    if !leaves && transitions + unlinks > 0 {
        return Err("changes on a list-loop iteration path that does not leave the loop");
    }
    Ok(())
}

/// Check one list iteration against `spec`. `Err` is a refusal: the ledger
/// property stays `Unknown` for this function.
pub fn check_ledger_iteration(
    region: &ListIteration,
    spec: &LedgerSpec<'_>,
) -> Result<LedgerLoopReading, String> {
    let reading = check_ledger_transitions(region.iteration(), spec)?;
    let exits = region.exits();
    let paths = region.iteration().paths();
    let mut outcomes = vec![Vec::new()];
    for (index, path) in paths.iter().enumerate() {
        let on_path = reading
            .sites
            .iter()
            .filter(|site| site.path == index)
            .map(|site| site.transition)
            .collect::<Vec<_>>();
        let unlinks = spec.pairing.map_or_else(Vec::new, |pairing| {
            path.operations
                .iter()
                .filter_map(|operation| match operation {
                    Op::Call {
                        function,
                        arguments,
                        ..
                    } if function == pairing.unlink => Some(arguments),
                    _ => None,
                })
                .collect()
        });
        path_admitted(exits[index], on_path.len(), unlinks.len())
            .map_err(|what| refusal(spec, what))?;
        if unlinks
            .iter()
            .any(|arguments| !matches!(arguments.as_slice(), [link] if current_link(link, region.element())))
        {
            return Err(refusal(
                spec,
                "is paired with an unlink of something other than the current element",
            ));
        }
        if exits[index] && !outcomes.contains(&on_path) {
            outcomes.push(on_path);
        }
    }
    Ok(LedgerLoopReading {
        function: reading.function,
        field: reading.field,
        sites: reading.sites,
        exits: exits.to_vec(),
        outcomes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A region as (leaves the loop, transitions, unlinks) per path.
    fn admits(paths: &[(bool, usize, usize)]) -> bool {
        paths.iter().all(|&(leaves, transitions, unlinks)| {
            path_admitted(leaves, transitions, unlinks).is_ok()
        })
    }

    #[test]
    fn admit_vectors() {
        // The pinned iteration: no match (continues), match with each arm
        // and `destroy` either way (leaves, one discharge, one unlink).
        assert!(admits(&[
            (true, 1, 1),
            (true, 1, 1),
            (true, 1, 1),
            (true, 1, 1),
            (true, 1, 1),
            (true, 1, 1),
            (false, 0, 0)
        ]));
        // No `break`: the matching path continues with its discharge.
        assert!(!admits(&[(false, 1, 1), (false, 0, 0)]));
        // A discharge outside the match: on the continuing path.
        assert!(!admits(&[(true, 1, 1), (false, 1, 0)]));
        // Two in one iteration.
        assert!(!admits(&[(true, 2, 2), (false, 0, 0)]));
        // An unlink without a discharge on a continuing path.
        assert!(!admits(&[(false, 0, 1)]));
        // Nothing at all: admitted, the loop changes nothing.
        assert!(admits(&[(false, 0, 0)]));
        assert!(admits(&[]));
    }
}
