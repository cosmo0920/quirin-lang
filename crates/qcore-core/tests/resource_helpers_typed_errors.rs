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

//! Card `RESOURCE-HELPERS-TYPED-ERRORS`: conformance controls for resource-helper
//! typed-error refusal, per-error-edge obligation preservation, clean recovery,
//! leaked error-return paths, and double-release on recovery.
//!
//! Pure Rust core IR tests (LLP64-safe; no C ABI or target-dependent types).

use qcore_core::resource_calls::{
    Argument, Function, Parameter, Program, RefusalCategory, ReturnValue, Statement, Type, check,
};
use qcore_core::std_buffer::BufferEvent;
use qcore_core::typed_errors::{
    CallExit, CallSummary, CatchClause, Effect, EffectRow, ErrorDeclarations, ErrorLedger, ErrorOp,
    ExitTag, LedgerTransition, TypedErrorError, analyze_typed_errors, check_no_unhandled_errors,
};

fn helper_fn(
    name: &str,
    parameters: Vec<Parameter>,
    result: Type,
    declared_effects: Option<EffectRow>,
    statements: Vec<Statement>,
) -> Function {
    Function {
        name: name.into(),
        parameters,
        result,
        declared_effects,
        statements,
    }
}

#[test]
fn resource_calls_refuses_declared_throws_effect_on_helper_fail_closed() {
    let helper = helper_fn(
        "alloc_or_throw",
        vec![],
        Type::OwnedBytes,
        Some(EffectRow::new([
            Effect::Alloc,
            Effect::Throws("Oom".into()),
        ])),
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "buf".into(),
                extent: 4,
            }),
            Statement::Return(ReturnValue::Move("buf".into())),
        ],
    );
    let main = helper_fn(
        "main",
        vec![],
        Type::Unit,
        None,
        vec![
            Statement::Call {
                binding: Some("b".into()),
                callee: 0,
                arguments: vec![],
            },
            Statement::Buffer(BufferEvent::Release { name: "b".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![helper, main],
        entry: 1,
    })
    .unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Effects);
    assert!(refusal.message.contains("typed error throws effects"));
}

#[test]
fn resource_calls_refuses_declared_throws_effect_on_entry_fail_closed() {
    let main = helper_fn(
        "main",
        vec![],
        Type::Unit,
        Some(EffectRow::new([Effect::Throws("IoErr".into())])),
        vec![Statement::Return(ReturnValue::Unit)],
    );
    let refusal = check(Program {
        functions: vec![main],
        entry: 0,
    })
    .unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Effects);
    assert!(refusal.message.contains("typed error throws effects"));
}

#[test]
fn resource_calls_refuses_double_release_and_leaked_live_owner_on_alloc_failure() {
    // Control 1: double-release inside a helper is refused as Ownership.
    let double_release = helper_fn(
        "double_release",
        vec![Parameter {
            name: "x".into(),
            ty: Type::OwnedBytes,
        }],
        Type::Unit,
        None,
        vec![
            Statement::Buffer(BufferEvent::Release { name: "x".into() }),
            Statement::Buffer(BufferEvent::Release { name: "x".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let main_double = helper_fn(
        "main",
        vec![],
        Type::Unit,
        None,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 2,
            }),
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![Argument::Move("b".into())],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![double_release, main_double],
        entry: 1,
    })
    .unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Ownership);

    // Control 2: releasing before re-allocating succeeds cleanly.
    let replace = helper_fn(
        "replace",
        vec![Parameter {
            name: "x".into(),
            ty: Type::OwnedBytes,
        }],
        Type::OwnedBytes,
        Some(EffectRow::new([Effect::Alloc])),
        vec![
            Statement::Buffer(BufferEvent::Release { name: "x".into() }),
            Statement::Buffer(BufferEvent::Acquire {
                name: "fresh".into(),
                extent: 4,
            }),
            Statement::Return(ReturnValue::Move("fresh".into())),
        ],
    );
    let main_clean = helper_fn(
        "main",
        vec![],
        Type::Unit,
        None,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 2,
            }),
            Statement::Call {
                binding: Some("out".into()),
                callee: 0,
                arguments: vec![Argument::Move("b".into())],
            },
            Statement::Buffer(BufferEvent::Release { name: "out".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    assert!(
        check(Program {
            functions: vec![replace, main_clean],
            entry: 1,
        })
        .is_ok()
    );
}

#[test]
fn typed_error_clean_recovery_discharges_obligations_and_joins_normal_ledger() {
    let decls = ErrorDeclarations::new(["AllocFail".to_owned()]);
    let allowed = EffectRow::new([Effect::Alloc, Effect::Throws("AllocFail".into())]);

    // Callee either acquires resource 1 normally or fails with AllocFail leaving
    // caller's baseline resource 0 untouched (zero local obligations).
    let summary = CallSummary::new()
        .add_normal(CallExit::new(
            LedgerTransition::new([], [1]).unwrap(),
            EffectRow::new([Effect::Alloc]),
        ))
        .add_error(
            "AllocFail",
            CallExit::new(LedgerTransition::identity(), EffectRow::default()),
        );

    let ops = vec![
        ErrorOp::Acquire(0),
        ErrorOp::Catch {
            body: vec![ErrorOp::Try(summary), ErrorOp::Drop(1)],
            clauses: vec![CatchClause {
                error: "AllocFail".into(),
                // Clean recovery: baseline still owns resource 0, no double-drop.
                handler: vec![],
            }],
        },
        ErrorOp::Drop(0),
    ];

    let exits = check_no_unhandled_errors(&decls, &allowed, ErrorLedger::default(), &ops)
        .expect("clean recovery should discharge all obligations and join normal ledger");
    let normal = exits.states(&ExitTag::Normal);
    assert!(!normal.is_empty());
    assert!(normal.iter().all(|s| s.ledger().ids().next().is_none()));
    assert!(
        !exits
            .inferred_effects()
            .contains(&Effect::Throws("AllocFail".into()))
    );
}

#[test]
fn typed_error_leaked_obligation_on_error_return_is_refused() {
    let decls = ErrorDeclarations::new(["HelperErr".to_owned()]);
    let allowed = EffectRow::new([Effect::Alloc, Effect::Throws("HelperErr".into())]);

    // Acquire resource 1 inside catch body and raise without releasing it:
    // catch must refuse because error-edge ledger retains leaked resource 1.
    let ops = vec![ErrorOp::Catch {
        body: vec![ErrorOp::Acquire(1), ErrorOp::Raise("HelperErr".into())],
        clauses: vec![CatchClause {
            error: "HelperErr".into(),
            handler: vec![],
        }],
    }];

    let err = analyze_typed_errors(&decls, &allowed, ErrorLedger::default(), &ops).unwrap_err();
    assert_eq!(
        err,
        TypedErrorError::CatchHasLocalObligations {
            error: "HelperErr".into(),
            baseline: ErrorLedger::default(),
            actual: ErrorLedger::new([1]),
        }
    );
}

#[test]
fn typed_error_propagation_never_silently_drops_live_obligations() {
    let decls = ErrorDeclarations::new(["HelperErr".to_owned()]);
    let allowed = EffectRow::new([Effect::Alloc, Effect::Throws("HelperErr".into())]);

    let ops = vec![ErrorOp::Acquire(7), ErrorOp::Raise("HelperErr".into())];
    let exits = analyze_typed_errors(&decls, &allowed, ErrorLedger::default(), &ops)
        .expect("declared error propagation records exact error-edge ledger");
    let err_states = exits.states(&ExitTag::Error("HelperErr".into()));
    assert_eq!(err_states.len(), 1);
    assert!(
        err_states[0].ledger().contains(7),
        "live resource 7 must remain tracked on the typed-error exit"
    );

    // At a no-throw boundary, the unhandled typed error is refused fail-closed.
    let unhandled =
        check_no_unhandled_errors(&decls, &allowed, ErrorLedger::default(), &ops).unwrap_err();
    assert_eq!(
        unhandled,
        TypedErrorError::UnhandledError("HelperErr".into())
    );
}

#[test]
fn typed_error_double_release_on_recovery_handler_is_refused() {
    let decls = ErrorDeclarations::new(["HelperErr".to_owned()]);
    let allowed = EffectRow::new([Effect::Alloc, Effect::Throws("HelperErr".into())]);

    // Acquire and release resource 0 before the catch region; when the body
    // raises HelperErr, a recovery handler attempting a second release of 0
    // must be refused fail-closed as ResourceNotLive(0).
    let ops = vec![
        ErrorOp::Acquire(0),
        ErrorOp::Drop(0),
        ErrorOp::Catch {
            body: vec![ErrorOp::Raise("HelperErr".into())],
            clauses: vec![CatchClause {
                error: "HelperErr".into(),
                handler: vec![ErrorOp::Drop(0)],
            }],
        },
    ];

    let err = analyze_typed_errors(&decls, &allowed, ErrorLedger::default(), &ops).unwrap_err();
    assert_eq!(err, TypedErrorError::ResourceNotLive(0));
}

#[test]
fn typed_error_callee_error_transition_double_release_is_refused() {
    let decls = ErrorDeclarations::new(["HelperErr".to_owned()]);
    let allowed = EffectRow::new([Effect::Alloc, Effect::Throws("HelperErr".into())]);

    // Callee error exit claims to release resource 0, which was already released.
    let summary = CallSummary::new().add_error(
        "HelperErr",
        CallExit::new(
            LedgerTransition::new([0], []).unwrap(),
            EffectRow::default(),
        ),
    );
    let ops = vec![
        ErrorOp::Acquire(0),
        ErrorOp::Drop(0),
        ErrorOp::Try(summary),
    ];

    let err = analyze_typed_errors(&decls, &allowed, ErrorLedger::default(), &ops).unwrap_err();
    assert_eq!(err, TypedErrorError::ResourceNotLive(0));
}

#[test]
fn typed_error_recovery_normal_ledger_mismatch_is_refused() {
    let decls = ErrorDeclarations::new(["HelperErr".to_owned()]);
    let allowed = EffectRow::new([Effect::Alloc, Effect::Throws("HelperErr".into())]);

    // Normal path keeps baseline resource 0 live; recovery handler drops 0,
    // causing normal and recovered ledgers to disagree at the catch join.
    let summary = CallSummary::new()
        .add_normal(CallExit::new(
            LedgerTransition::identity(),
            EffectRow::default(),
        ))
        .add_error(
            "HelperErr",
            CallExit::new(LedgerTransition::identity(), EffectRow::default()),
        );
    let ops = vec![
        ErrorOp::Acquire(0),
        ErrorOp::Catch {
            body: vec![ErrorOp::Try(summary)],
            clauses: vec![CatchClause {
                error: "HelperErr".into(),
                handler: vec![ErrorOp::Drop(0)],
            }],
        },
    ];

    let err = analyze_typed_errors(&decls, &allowed, ErrorLedger::default(), &ops).unwrap_err();
    assert_eq!(err, TypedErrorError::CatchNormalLedgerMismatch);
}
