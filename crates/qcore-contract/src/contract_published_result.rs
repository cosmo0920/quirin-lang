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

//! Card **O00-CHUNK-BACKEND-CONSTRUCTORS** (contract specification §C04.34,
//! grammar G05, gateway rule 126): a result that a parameter's member also
//! holds, read total-or-reject like every other clause.
//!
//! ```text
//! ensures normal resource_result_published(P, TAG.FIELD, CLOSER, ...);
//! ```
//!
//! The callee stores its new object into `P->FIELD` before it knows its
//! result. After a non-null result the member is the result. After a null
//! result the member is indeterminate: its old value, or a pointer to an
//! object the callee has already released, and the caller cannot tell which.
//! The closers are the functions that release the member's object while they
//! only borrow `P`.
//!
//! `P` is a `ptr<mut, u8>` parameter, `resource_borrowed`, with no kind; the
//! result is a `ptr<mut, u8>`, `resource_return_owned(nullable)`, with no
//! kind. The clause stands once, beside plain borrowed parameters and member
//! invocations of a callback only. The declaration is withheld from the
//! function map (the loader), so a consumer that does not know the clause
//! sees an uncontracted callee.

use std::collections::BTreeMap;

use qcore_schemas::callback::CallbackClause;
use qcore_schemas::contract::{
    ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::retained_by::{PublishedResult, RetainingContract};

/// The predicate.
pub(super) const RESULT_PUBLISHED: &str = "resource_result_published";

/// The refusal of a clause beside anything it does not stand beside.
const PLACEMENT: &str = "a published result stands only beside `resource_borrowed` \
     parameters without a kind, `resource_return_owned(nullable)` and member invocations of a \
     callback";

/// The clause as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Written {
    parameter: String,
    tag: String,
    field: String,
    closers: Vec<String>,
}

fn is_identifier(text: &str) -> bool {
    !text.starts_with(|ch: char| ch.is_ascii_digit())
        && !text.is_empty()
        && text
            .chars()
            .all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

/// Read `resource_result_published(P, TAG.FIELD, CLOSER, ...)`; `None` for
/// any other predicate.
///
/// # Errors
/// A malformed clause of this predicate.
pub(super) fn clause(expression: &str) -> Result<Option<Written>, String> {
    let Some(rest) = expression.trim().strip_prefix(RESULT_PUBLISHED) else {
        return Ok(None);
    };
    let malformed = || {
        format!(
            "malformed `{RESULT_PUBLISHED}` clause `{expression}`: write \
             `{RESULT_PUBLISHED}(PARAMETER, TAG.FIELD, CLOSER, ...)`"
        )
    };
    let inner = rest
        .trim_start()
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .ok_or_else(malformed)?;
    let words = inner.split(',').map(str::trim).collect::<Vec<_>>();
    let [parameter, member, closers @ ..] = words.as_slice() else {
        return Err(malformed());
    };
    let (tag, field) = member.split_once('.').ok_or_else(malformed)?;
    let (tag, field) = (tag.trim(), field.trim());
    if closers.is_empty()
        || ![*parameter, tag, field]
            .iter()
            .chain(closers)
            .all(|word| is_identifier(word))
    {
        return Err(malformed());
    }
    Ok(Some(Written {
        parameter: (*parameter).to_owned(),
        tag: tag.to_owned(),
        field: field.to_owned(),
        closers: closers.iter().map(|&closer| closer.to_owned()).collect(),
    }))
}

/// The declaration's published result, checked against everything else it
/// states. `declared` holds every other clause already read.
///
/// # Errors
/// The first requirement of the module header that does not hold.
pub(super) fn declaration(
    written: &[Written],
    declared: &RetainingContract,
    parameter_types: &[String],
    return_type: &str,
    names: &BTreeMap<&str, usize>,
    own_name: &str,
) -> Result<Option<PublishedResult>, String> {
    let clause = match written {
        [] => return Ok(None),
        [clause] => clause,
        _ => {
            return Err(format!(
                "a declaration states at most one `{RESULT_PUBLISHED}`"
            ));
        }
    };
    let parameter = *names
        .get(clause.parameter.as_str())
        .ok_or_else(|| format!("unknown parameter {}", clause.parameter))?;
    if parameter_types[parameter] != "ptr<mut, u8>" || return_type != "ptr<mut, u8>" {
        return Err(format!(
            "`{RESULT_PUBLISHED}` names a `ptr<mut, u8>` parameter of a declaration that returns \
             `ptr<mut, u8>`"
        ));
    }
    let plain = ResourceFunctionContract {
        parameters: vec![ResourceParameterMode::Borrowed; parameter_types.len()],
        result: ResourceReturnMode::Owned { nullable: true },
        ..ResourceFunctionContract::default()
    };
    let mut alone = RetainingContract::custody_only(plain);
    alone.callbacks.clone_from(&declared.callbacks);
    if alone != *declared
        || !declared
            .callbacks
            .iter()
            .all(|clause| matches!(clause, CallbackClause::MemberInvoked { .. }))
    {
        return Err(PLACEMENT.into());
    }
    for (index, closer) in clause.closers.iter().enumerate() {
        if closer == own_name || clause.closers[..index].contains(closer) {
            return Err(format!(
                "`{RESULT_PUBLISHED}` names each closer once and never the declaration itself: \
                 `{closer}`"
            ));
        }
    }
    Ok(Some(PublishedResult {
        parameter,
        tag: clause.tag.clone(),
        field: clause.field.clone(),
        closers: clause.closers.clone(),
    }))
}

#[cfg(test)]
mod tests {
    use crate::contract_loader::load_resource_contract_sources;
    use std::collections::BTreeMap;

    const PLAIN: &str = "ensures normal resource_borrowed(c); ensures normal resource_borrowed(p); \
         ensures normal resource_return_owned(nullable);";
    const CLAUSE: &str = "ensures normal resource_result_published(p, rec.member, closes);";

    fn load(signature: &str, clauses: &str) -> Result<super::RetainingContract, String> {
        let text = format!(
            "module contract;\nextern fn opens({signature}\ncontract {{\n    requires \
             resource_contract_v1;\n    {clauses}\n}};\n"
        );
        let loaded = load_resource_contract_sources(&BTreeMap::from([("m.qv".to_owned(), text)]))?;
        assert!(!loaded.functions().contains_key("opens"));
        Ok(loaded.retaining()["opens"].clone())
    }

    const SIGNATURE: &str = "c: ptr<mut, u8>, p: ptr<mut, u8>) -> ptr<mut, u8>";

    #[test]
    fn a_published_result_loads_and_is_withheld_from_the_function_map() {
        let declared = load(SIGNATURE, &format!("{PLAIN} {CLAUSE}")).expect("loads");
        let published = declared.published_result.expect("the clause");
        assert_eq!(published.parameter, 1);
        assert_eq!(
            (published.tag.as_str(), published.field.as_str()),
            ("rec", "member")
        );
        assert_eq!(published.closers, ["closes"]);
        let invoked = "ensures normal resource_callback_member_invoked(c, opts.log, c, _);";
        let beside = load(SIGNATURE, &format!("{PLAIN} {invoked} {CLAUSE}")).expect("loads");
        assert!(beside.published_result.is_some());
        assert_eq!(beside.callbacks.len(), 1);
    }

    #[test]
    fn every_other_shape_is_refused() {
        let owned = PLAIN.replace("owned(nullable)", "owned(nonnull)");
        let none = PLAIN.replace("return_owned(nullable)", "return_none()");
        let released = PLAIN.replace("borrowed(p)", "released(p, nonnull)");
        let published = |arguments: &str| {
            format!("{PLAIN} ensures normal resource_result_published({arguments});")
        };
        for clauses in [
            format!("{owned} {CLAUSE}"),
            format!("{none} {CLAUSE}"),
            format!("{released} {CLAUSE}"),
            format!("{PLAIN} {CLAUSE} {CLAUSE}"),
            format!("{PLAIN} ensures normal resource_retained_by(c, p); {CLAUSE}"),
            format!("{PLAIN} ensures normal resource_written(c); {CLAUSE}"),
            format!(
                "{PLAIN} ensures normal resource_on_return(ne, 0, resource_written(c)); {CLAUSE}"
            ),
            format!("{PLAIN} ensures normal resource_no_return(); {CLAUSE}"),
            published("p, rec.member"),
            published("p, member, closes"),
            published("p, rec.a.b, closes"),
            published("q, rec.member, closes"),
            published("p, rec.member, closes, closes"),
            published("p, rec.member, opens"),
            published("p, rec.member, "),
        ] {
            assert!(load(SIGNATURE, &clauses).is_err(), "{clauses}");
        }
        for signature in [
            "c: ptr<mut, u8>, p: ptr<const, u8>) -> ptr<mut, u8>",
            "c: ptr<mut, u8>, p: ptr<mut, u8>) -> ptr<const, u8>",
        ] {
            assert!(
                load(signature, &format!("{PLAIN} {CLAUSE}")).is_err(),
                "{signature}"
            );
        }
    }

    /// A literal precondition and a review marker are kept outside the retaining
    /// declaration, so each is refused on its own; the same text without it loads.
    #[test]
    fn a_literal_premise_and_a_review_marker_are_refused_beside_it() {
        const COUNTED: &str = "c: ptr<mut, u8>, p: ptr<mut, u8>, n: i32) -> ptr<mut, u8>";
        let counted = format!("{PLAIN} ensures normal resource_borrowed(n); {CLAUSE}");
        assert!(load(COUNTED, &counted).is_ok());
        let literal = format!("requires resource_literal_argument(n, 0); {counted}");
        assert!(load(COUNTED, &literal).is_err());
        let held = counted.replace(
            "resource_borrowed(c)",
            "resource_review_pending(resource_borrowed(c), \"why\", rewrite_before_acceptance)",
        );
        assert!(load(COUNTED, &held).is_err());
    }
}
