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

//! Card **CUSTODY-BREAKAGE-ERRNO-WRITE-SET** (gateway rule 5h):
//! parser for declared per-callee `errno` write-set clauses.
//!
//! Three mutually exclusive `ensures normal` clauses are admitted:
//!
//! - `ensures normal resource_errno_no_store();`
//!   The callee never stores into `errno` on any normal return.
//! - `ensures normal resource_errno_no_store_on_success();`
//!   On its success arm (returning a live acquired resource), the callee
//!   stores nothing into `errno`; on failure it may store an unspecified
//!   value.
//! - `ensures normal resource_errno_may_store(K1, K2, ...);`
//!   The callee may store only the listed non-negative decimal integer values
//!   into `errno` (e.g. `34` for `ERANGE`).
//!
//! Absence of any clause is fail-closed (`None` on
//! [`qcore_schemas::contract::ResourceFunctionContract::errno_write_set`]):
//! the callee is neither proven to preserve `errno` nor documented to store
//! any value, preserving CB-5's `Unknown` refusal.

use std::collections::BTreeSet;

use qcore_schemas::contract::ErrnoWriteSet;

pub const NO_STORE_PREDICATE: &str = "resource_errno_no_store";
pub const NO_STORE_ON_SUCCESS_PREDICATE: &str = "resource_errno_no_store_on_success";
pub const MAY_STORE_PREDICATE: &str = "resource_errno_may_store";

/// Returns `true` when `expression` begins with one of the three errno
/// write-set predicate names followed by `(`.
#[must_use]
pub fn is_errno_write_set_clause(expression: &str) -> bool {
    let trimmed = expression.trim_start();
    [
        NO_STORE_ON_SUCCESS_PREDICATE,
        NO_STORE_PREDICATE,
        MAY_STORE_PREDICATE,
    ]
    .into_iter()
    .any(|name| {
        trimmed
            .strip_prefix(name)
            .is_some_and(|rest| rest.trim_start().starts_with('('))
    })
}

/// Parses one errno write-set clause.
///
/// Rejects malformed syntax, unexpected arguments on the zero-argument forms,
/// empty argument lists, non-decimal or octal-prefixed literals, and duplicate
/// literals.
pub fn parse_errno_write_set_clause(expression: &str) -> Result<ErrnoWriteSet, String> {
    let trimmed = expression.trim();
    if let Some(args) = strip_call(trimmed, NO_STORE_ON_SUCCESS_PREDICATE)? {
        if !args.is_empty() {
            return Err(format!(
                "`{NO_STORE_ON_SUCCESS_PREDICATE}` takes no arguments"
            ));
        }
        return Ok(ErrnoWriteSet::NoStoreOnSuccess);
    }
    if let Some(args) = strip_call(trimmed, NO_STORE_PREDICATE)? {
        if !args.is_empty() {
            return Err(format!("`{NO_STORE_PREDICATE}` takes no arguments"));
        }
        return Ok(ErrnoWriteSet::NoStore);
    }
    if let Some(args) = strip_call(trimmed, MAY_STORE_PREDICATE)? {
        if args.is_empty() {
            return Err(format!(
                "`{MAY_STORE_PREDICATE}` requires at least one non-negative decimal integer literal"
            ));
        }
        let mut values = BTreeSet::new();
        for raw in args.split(',') {
            let token = raw.trim();
            if !is_decimal_literal(token) {
                return Err(format!(
                    "`{MAY_STORE_PREDICATE}` argument `{token}` is not an unsuffixed decimal integer literal"
                ));
            }
            if !values.insert(token.to_owned()) {
                return Err(format!("duplicate `{MAY_STORE_PREDICATE}` value `{token}`"));
            }
        }
        return Ok(ErrnoWriteSet::MayStore(values));
    }
    Err(format!("not an errno write-set clause: `{expression}`"))
}

fn strip_call<'a>(trimmed: &'a str, predicate: &str) -> Result<Option<&'a str>, String> {
    let Some(rest) = trimmed.strip_prefix(predicate) else {
        return Ok(None);
    };
    let rest = rest.trim_start();
    if !rest.starts_with('(') {
        return Ok(None);
    }
    let Some(inner) = rest.strip_prefix('(').and_then(|s| s.strip_suffix(')')) else {
        return Err(format!("unclosed `{predicate}(...)` clause"));
    };
    Ok(Some(inner.trim()))
}

/// Exact decimal literal boundary matching `scalar_accessor_condition.rs`:
/// non-empty ASCII digits with no leading zero on multi-digit values.
fn is_decimal_literal(token: &str) -> bool {
    !token.is_empty()
        && token.bytes().all(|b| b.is_ascii_digit())
        && !(token.len() > 1 && token.starts_with('0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_valid_errno_write_set_forms() {
        assert_eq!(
            parse_errno_write_set_clause("resource_errno_no_store()"),
            Ok(ErrnoWriteSet::NoStore)
        );
        assert_eq!(
            parse_errno_write_set_clause("resource_errno_no_store_on_success()"),
            Ok(ErrnoWriteSet::NoStoreOnSuccess)
        );
        assert_eq!(
            parse_errno_write_set_clause("resource_errno_may_store(34)"),
            Ok(ErrnoWriteSet::MayStore(BTreeSet::from(["34".to_owned()])))
        );
        assert_eq!(
            parse_errno_write_set_clause("resource_errno_may_store(22, 34, 0)"),
            Ok(ErrnoWriteSet::MayStore(BTreeSet::from([
                "0".to_owned(),
                "22".to_owned(),
                "34".to_owned(),
            ])))
        );
    }

    #[test]
    fn rejects_malformed_errno_write_set_forms() {
        for bad in [
            "resource_errno_no_store(34)",
            "resource_errno_no_store_on_success(1)",
            "resource_errno_may_store()",
            "resource_errno_may_store(-1)",
            "resource_errno_may_store(034)",
            "resource_errno_may_store(ERANGE)",
            "resource_errno_may_store(34u)",
            "resource_errno_may_store(34, 34)",
            "resource_errno_may_store(34, )",
        ] {
            assert!(
                parse_errno_write_set_clause(bad).is_err(),
                "must reject `{bad}`"
            );
        }
    }
}
