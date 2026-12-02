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

//! Card **HANDOFF-STORED-RETURN-OBJECT-TYPE** (gateway rule 12m amended): rule
//! 12m's direct-call reading of a hand-off declaration reads a test of
//! `(NAME = f(…))` (written, or made by the stored-return rewrite it shares
//! with rule 11r(2)) as a test of `f`'s result only when Clang types every
//! store of the call into `NAME` at the call's line as an object that holds
//! every value of the result's type unchanged.
//!
//! The reading is rule 11r(11)'s, reused: the same Clang AST reader
//! (`legacy_relational_object_type.rs`, `unheld`) under
//! [`crate::relational_object_type::handoff_spellings_hold`], which is rule
//! 11r(11)'s predicate ([`crate::relational_object_type::holds_every_value`])
//! or the identical type. A hand-off's result is an enumeration (its guard's
//! constant is an enumerator of the result type), which the predicate never
//! ranks, so in practice only an object of the result's own type is
//! admitted. A store Clang does not show, or any other object, refuses
//! `callback-handoff-direct`, naming both types. This runs before, and in
//! addition to, the calling body's reading (`direct_admission`), which still
//! refuses a store Clang writes any conversion into.
//! `QCore.HandOffStoredReturnObjectType`.

use qcore_schemas::handoff::HandOff;

use super::super::Parser;
use crate::callback_contracts::refusal;
use crate::handoff_branch::DIRECT;
use crate::relational_object_type::handoff_spellings_hold;

impl Parser<'_> {
    /// Rule 12m (amended): `Err` with the refusal when the test of `name`,
    /// storing the call of `callee` on `line`, is not a test of its result.
    pub(super) fn handoff_stored_object(
        &self,
        name: &str,
        callee: &str,
        handoff: &HandOff,
        line: usize,
    ) -> Result<(), String> {
        match self.stored_object_unheld(name, callee, line, &handoff_spellings_hold) {
            None => Ok(()),
            Some(unheld) => Err(refusal(
                callee,
                &format!(
                    "it hands its parameter {} to the callback only when `{}`, and its result is \
                     {}",
                    handoff.parameter,
                    handoff.guard.spelling(),
                    unheld.detail(name)
                ),
                DIRECT,
            )),
        }
    }
}
