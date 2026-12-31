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

//! Pinned contracts that are not in force (card
//! **W45-CONTRACT-REVISION-MODE**, contract spec §C06.2).
//!
//! A pinned contract is in force only where the audited source matches the
//! identity its lock records. The audit (`qcore_audit::contract_revision`)
//! compares every pinned declaration with its lock before any unit is
//! analysed and withholds each mismatch: the contract leaves the function map
//! and is recorded in `ResourceContracts::pin_mismatch`. A withheld contract
//! discharges nothing and accuses nothing, so every call site that would have
//! applied it stays `Unknown`, and the refusal names the mismatch
//! (`contract-pin-mismatch`) rather than an absent declaration.
//!
//! The hold is applied exactly as a declaration awaiting human review is held
//! (`legacy_review_hold`, itself the LOADER-ABI technique): every call site of
//! a withheld callee is rewritten to a marked, undeclared name before any
//! reader sees the token stream, and the statement that calls it refuses with
//! [`hold_description`]. The rewrite is decided from the token stream and the
//! environment alone, so W4 derivation, W4 validation and certificate
//! rechecks reproduce it. A function *defined* in the unit under a withheld
//! name is analysed as an undeclared definition, and its callers stay held
//! whatever its body proves: the pin says the reviewed identity is not the
//! audited one, and nothing the analysis derives can restore it.
//!
//! Monotone in the refusing direction, for the reason the review hold is: a
//! held call is an unmodelled call, so no verdict moves towards `Safe` or
//! towards `Unsafe` because a pin does not match.

use qcore_schemas::contract::ResourceContracts;

use super::Token;
use super::declared_abi::is_call_position;

/// The stable reason key of a held call, and the spelling of its closed
/// reason category (`ReasonCategory::ContractPinMismatch`).
pub const CONTRACT_PIN_MISMATCH: &str = "contract-pin-mismatch";

/// The prefix a held callee's call sites are rewritten with, reserved for this
/// rewrite. A source that spells it itself is escaped before this rewrite runs
/// (card W45-SR5-SOUNDNESS, `reserved_spelling`): a held call is `Pending`, so
/// a source-spelled prefix read as one would forge a human-resolvable reason.
pub(crate) const HELD_PREFIX: &str = "qcore_pin_mismatch__";

/// The original callee a rewritten name stands for.
pub(crate) fn held_callee(function: &str) -> Option<&str> {
    function.strip_prefix(HELD_PREFIX)
}

/// The refusal a held call site carries.
#[must_use]
pub fn hold_description(callee: &str) -> String {
    format!(
        "call to `{callee}` whose pinned contract is not in force: the audited source does not \
         match its lock ({CONTRACT_PIN_MISMATCH})"
    )
}

/// Card OPENSSL-PROVIDER-PLUGIN: the refusal a call site carries when its
/// callee's contract is withheld because the audited library version is
/// outside its range, unreadable or ambiguous (`reason`, a
/// `LibraryVersionFailure` key). It is **not** a [`held_call`]: no person's
/// review puts the contract in force at that version, so the call is
/// `Unknown`, never `Pending` (the user's split of 2026-11-16). A version that
/// only differs from the pinned one keeps [`hold_description`] and is
/// `Pending`.
#[must_use]
pub fn library_version_hold_description(callee: &str, reason: &str) -> String {
    format!(
        "call to `{callee}` whose contract is not in force at the audited library version \
         ({reason})"
    )
}

/// Card QUIRIN-AUDIT-CONNECT (contract spec C15.2): the refusal a call site
/// carries when its callee's contract is withheld because a dependency it
/// declares on another crate's contract does not resolve
/// (`dependency-unresolved`). Like [`library_version_hold_description`] it
/// is no [`held_call`]: no person's review of this contract resolves it, so
/// the call is `Unknown` (`missing-premise`). A changed target digest
/// (`dependency-changed`) keeps [`hold_description`] and is `Pending`.
#[must_use]
pub fn dependency_hold_description(callee: &str) -> String {
    format!(
        "call to `{callee}` whose declared contract dependency does not resolve \
         (dependency-unresolved)"
    )
}

/// Card W45-REVISION-PIN-ROUTES: the refusal a call site carries when its
/// callee's contract carries a pinned revision mode whose pin was never
/// evaluated against an audited source on this route (`unevaluated-pin`).
/// It is **not** a [`held_call`]: no human re-pin resolves an unevaluated
/// route, so the call is `Unknown` (fail-closed), never `Pending` or `Safe`.
#[must_use]
pub fn unevaluated_pin_hold_description(callee: &str) -> String {
    format!(
        "call to `{callee}` whose pinned contract has not been evaluated against an audited \
         source on this route (unevaluated-pin)"
    )
}

/// The description a held call site of `callee` carries, by the reason its
/// declaration is withheld for.
#[must_use]
pub fn hold_description_for(callee: &str, contracts: &ResourceContracts) -> String {
    if contracts.is_unevaluated_pin(callee) {
        return unevaluated_pin_hold_description(callee);
    }
    match contracts.pin_mismatch().get(callee) {
        Some(withheld)
            if withheld.reason.is_dependency() && !withheld.reason.is_human_resolvable() =>
        {
            dependency_hold_description(callee)
        }
        Some(withheld) if !withheld.reason.is_human_resolvable() => {
            library_version_hold_description(callee, withheld.reason.as_str())
        }
        _ => hold_description(callee),
    }
}

/// The callee a held call site's refusal names, if `description` is one.
#[must_use]
pub fn held_call(description: &str) -> Option<&str> {
    description
        .strip_prefix("call to `")?
        .strip_suffix(&format!(
            "` whose pinned contract is not in force: the audited source does not match its lock \
         ({CONTRACT_PIN_MISMATCH})"
        ))
}

/// Rewrite every call site of a withheld pinned callee (or an unevaluated
/// pinned callee on a route that never ran `apply_pins`) so that the rest of
/// the analyzer sees an uncontracted, *named* callee. `None` means the stream
/// is unchanged.
pub(crate) fn hold_call_sites(
    tokens: &[Token],
    contracts: &ResourceContracts,
) -> Option<Vec<Token>> {
    let withheld = contracts.pin_mismatch();
    let unevaluated = contracts.unevaluated_pins();
    if withheld.is_empty() && unevaluated.is_empty() {
        return None;
    }
    let mut rewritten: Option<Vec<Token>> = None;
    for index in 0..tokens.len() {
        if tokens.get(index + 1).is_none_or(|token| token.text != "(") {
            continue;
        }
        let name = &tokens[index].text;
        if (!withheld.contains_key(name) && !unevaluated.contains(name))
            || !is_call_position(tokens, index)
        {
            continue;
        }
        let target = rewritten.get_or_insert_with(|| tokens.to_vec());
        target[index].text = format!("{HELD_PREFIX}{}", tokens[index].text);
    }
    rewritten
}
