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

//! Card **FLB-SDS-REALLOC-CONTRACTS** (gateway rule 109): the route-G hook of
//! [`crate::realloc_co_actual`]. At a reallocating call whose reallocated
//! actual is bound to exactly one tracked identity, a name the call's other
//! actuals mention that is bound to that identity refuses the call
//! (`reallocation-co-actual`, `Unknown`, never accused). The refusal marks
//! the old object's effect unresolved and the body unmodeled; the call's own
//! reading then applies unchanged, so the rule only ever adds a refusal.

use std::collections::BTreeSet;

use qcore_schemas::contract::{ResourceFunctionContract, ResourceReturnMode};

use super::{AbstractState, LegacyDiagnostic, LegacyDiagnosticKind};
use crate::realloc_co_actual::{CO_ACTUAL, ReallocOutcome, decide_co_actuals};

/// Refuse the call when one of `reads` is bound to the identity the
/// reallocated actual holds.
#[allow(clippy::too_many_arguments)]
pub(super) fn check(
    function: &str,
    line: usize,
    called: &str,
    arguments: &[Option<String>],
    contract: &ResourceFunctionContract,
    reads: &[String],
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let ResourceReturnMode::Reallocated { parameter, .. } = contract.result else {
        return;
    };
    let Some(source) = arguments.get(parameter).and_then(Option::as_deref) else {
        return;
    };
    let Some(old) = state.pointers.get(source).cloned() else {
        return;
    };
    // The reallocation's own validation decides every binding that is not
    // one identity; this rule only reads the one it would replace.
    let [site] = old.targets.iter().copied().collect::<Vec<_>>()[..] else {
        return;
    };
    let alias = reads.iter().find(|name| {
        state
            .pointers
            .get(name.as_str())
            .is_some_and(|pointer| pointer.targets.contains(&site))
    });
    if decide_co_actuals(ReallocOutcome::Replace, alias.is_some()) == ReallocOutcome::Replace {
        return;
    }
    let name = alias.map_or("?", String::as_str);
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported {
            description: format!(
                "call to `{called}` reallocating `{source}`: {CO_ACTUAL}: the actual naming \
                 `{name}` of the same call may be read after the object is freed"
            ),
        },
    });
    state.unmodeled = true;
    super::mark_unresolved_effect(state, &old);
}
