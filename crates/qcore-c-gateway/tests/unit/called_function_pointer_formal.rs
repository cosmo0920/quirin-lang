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

use std::collections::{BTreeMap, BTreeSet};

use super::{
    CallDecision, DECISION_VECTORS, ParsedCallbackCall, called_as_formal_in, decide,
    decide_at_transfer, extract, parse_return, parse_statement, summary_publication_allowed,
};
use crate::legacy_c::{AbstractPointer, Token};

fn tokenize(src: &str) -> Vec<Token> {
    src.split_whitespace()
        .map(|w| Token {
            text: w.to_owned(),
            line: 1,
            separated_sign: false,
            offset: None,
        })
        .collect()
}

fn words(src: &str) -> Vec<&str> {
    src.split_whitespace().collect()
}

#[test]
fn decision_vectors_hold() {
    for &(rebound, volatile, unmodeled_arg, guarded_nonnull, tracked_arg, tracked_dest, expected) in
        DECISION_VECTORS
    {
        assert_eq!(
            decide(
                rebound,
                volatile,
                unmodeled_arg,
                guarded_nonnull,
                tracked_arg,
                tracked_dest
            ),
            expected,
            "rebound={rebound} volatile={volatile} unmodeled={unmodeled_arg} \
             guarded={guarded_nonnull} tracked_arg={tracked_arg} tracked_dest={tracked_dest}"
        );
    }
}

/// Bound 1-to-1 to `QCore.CalledFunctionPointerFormal.decisionVectors`.
#[test]
fn lean_vectors_match_the_rust_table() {
    let lean: &[(bool, bool, bool, bool, bool, bool, CallDecision)] = &[
        (false, false, false, true, false, false, CallDecision::Admit),
        (
            false,
            true,
            false,
            true,
            false,
            false,
            CallDecision::RefuseVolatile,
        ),
        (
            true,
            true,
            false,
            true,
            false,
            false,
            CallDecision::RefuseVolatile,
        ),
        (
            true,
            false,
            false,
            true,
            false,
            false,
            CallDecision::RefuseRebound,
        ),
        (
            false,
            false,
            true,
            true,
            false,
            false,
            CallDecision::RefuseUnmodeledArgument,
        ),
        (
            false,
            false,
            false,
            false,
            false,
            false,
            CallDecision::RefuseUnguardedNull,
        ),
        (
            false,
            false,
            false,
            true,
            true,
            false,
            CallDecision::RefuseTrackedArgument,
        ),
        (
            false,
            false,
            false,
            true,
            false,
            true,
            CallDecision::RefuseTrackedDestination,
        ),
    ];
    assert_eq!(lean, DECISION_VECTORS);
}

#[test]
fn summary_publication_is_withheld_for_called_fp_formals() {
    assert!(!summary_publication_allowed(true));
    assert!(summary_publication_allowed(false));
}

#[test]
fn extracts_eligible_and_refused_called_fp_formals() {
    // Eligible direct call f(x).
    let tokens = tokenize("void apply ( int x , void ( * cb ) ( int ) ) { if ( cb ) cb ( x ) ; }");
    let formals = extract(&tokens, "apply");
    assert!(formals.admitted.contains("cb"));
    assert!(formals.refused.is_empty());

    // Eligible dereferenced call (*f)(x).
    let tokens =
        tokenize("void apply ( int x , void ( * cb ) ( int ) ) { if ( cb ) ( * cb ) ( x ) ; }");
    let formals = extract(&tokens, "apply");
    assert!(formals.admitted.contains("cb"));

    // Rebound formal is refused, never admitted.
    let tokens =
        tokenize("void apply ( int x , void ( * cb ) ( int ) ) { cb = other ; cb ( x ) ; }");
    let formals = extract(&tokens, "apply");
    assert!(!formals.admitted.contains("cb"));
    assert_eq!(formals.refused.get("cb"), Some(&"rebound"));

    // Volatile formal is refused, never admitted.
    let tokens = tokenize(
        "void apply ( int x , void ( * volatile cb ) ( int ) ) { if ( cb ) cb ( x ) ; }",
    );
    let formals = extract(&tokens, "apply");
    assert!(!formals.admitted.contains("cb"));
    assert_eq!(formals.refused.get("cb"), Some(&"volatile"));

    // Never-called formal is not in either set (handled by rule 74b).
    let tokens = tokenize("void set ( int x , void ( * cb ) ( int ) ) { s -> cb = cb ; }");
    let formals = extract(&tokens, "set");
    assert!(formals.is_empty());
}

#[test]
fn member_calls_are_not_confused_with_formal_calls() {
    assert!(!called_as_formal_in(&words("s -> cb ( x ) ;"), "cb"));
    assert!(!called_as_formal_in(&words("s . cb ( x ) ;"), "cb"));
    assert!(called_as_formal_in(&words("cb ( x ) ;"), "cb"));
    assert!(called_as_formal_in(&words("( * cb ) ( x ) ;"), "cb"));
}

#[test]
fn parses_statement_and_return_spellings() {
    let tokens = tokenize("int apply ( int x , int ( * cb ) ( int ) ) { return cb ( x ) ; }");
    let formals = extract(&tokens, "apply");

    assert_eq!(
        parse_statement(&words("cb ( x )"), &formals),
        Some(ParsedCallbackCall::Admitted {
            formal: "cb".to_owned(),
            dereferenced: false,
            destination: None,
            argument_names: vec!["x".to_owned()],
        })
    );
    assert_eq!(
        parse_statement(&words("( * cb ) ( x )"), &formals),
        Some(ParsedCallbackCall::Admitted {
            formal: "cb".to_owned(),
            dereferenced: true,
            destination: None,
            argument_names: vec!["x".to_owned()],
        })
    );
    assert_eq!(
        parse_statement(&words("r = ( * cb ) ( x , 1 )"), &formals),
        Some(ParsedCallbackCall::Admitted {
            formal: "cb".to_owned(),
            dereferenced: true,
            destination: Some("r".to_owned()),
            argument_names: vec!["x".to_owned()],
        })
    );
    assert_eq!(
        parse_return(&words("cb ( x )"), &formals),
        Some(ParsedCallbackCall::Admitted {
            formal: "cb".to_owned(),
            dereferenced: false,
            destination: None,
            argument_names: vec!["x".to_owned()],
        })
    );
    // Address-of in argument is refused fail-closed.
    assert!(matches!(
        parse_statement(&words("cb ( & x )"), &formals),
        Some(ParsedCallbackCall::Refused { .. })
    ));
}

#[test]
fn transfer_decision_enforces_null_guard_and_custody() {
    let guarded = BTreeSet::from(["cb".to_owned()]);
    let empty_guard = BTreeSet::new();
    let empty_ptrs = BTreeMap::new();
    let tracked_p = BTreeMap::from([("p".to_owned(), AbstractPointer::default())]);

    // Guarded + untracked arg -> admitted.
    assert_eq!(
        decide_at_transfer("cb", None, &["x".to_owned()], &guarded, &empty_ptrs),
        Ok(None)
    );
    // Unguarded -> refused.
    assert!(decide_at_transfer("cb", None, &["x".to_owned()], &empty_guard, &empty_ptrs).is_err());
    // Tracked arg -> refused.
    assert!(decide_at_transfer("cb", None, &["p".to_owned()], &guarded, &tracked_p).is_err());
    // Tracked destination -> refused.
    assert!(decide_at_transfer("cb", Some("p"), &["x".to_owned()], &guarded, &tracked_p).is_err());
}
