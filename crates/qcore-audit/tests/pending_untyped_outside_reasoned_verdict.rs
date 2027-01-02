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

//! Conformance test for card **PENDING-UNTYPED-OUTSIDE-REASONEDVERDICT**
//! (language specification §L21.2):
//!
//! * Every `PendingReason` variant round-trips through `PendingReason::from_code`,
//!   `Verdict::from_status_with_reason`, `ReasonedVerdict::from_status_with_reason`,
//!   `checkpoint::unit_verdict_with_reason`, `checkpoint::row_unit_verdict`,
//!   `subcommand_plugins::host_verdicts`, and `revision_compare::compare`.
//! * A bare `"Pending"` without a human-resolvable `reason_code` (or paired with
//!   a non-human-resolvable reason code) fails closed to `Unknown` across every
//!   read-back path.
//! * The gateway's `held_call_pending_reason` / `diagnostic_pending_reason`
//!   backs every gateway `Verdict::Pending` with a typed `PendingReason`.

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::checkpoint::{row_unit_verdict, unit_verdict_with_reason};
use qcore_audit::revision_compare;
use qcore_audit::subcommand_plugins::host_verdicts;
use qcore_c_gateway::legacy_c::verdict::{
    diagnostic_pending_reason, diagnostic_verdict, held_call_pending_reason,
};
use qcore_c_gateway::legacy_c::{LegacyDiagnosticKind, pin_hold, review_hold};
use qcore_schemas::reason::ReasonCategory;
use qcore_schemas::verdict::{PendingReason, ReasonedVerdict, Verdict};
use serde_json::json;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

#[test]
fn typed_pending_reason_preserved_and_unreasoned_pending_fails_closed() {
    for reason in PendingReason::ALL {
        let code = reason.category().as_str();
        assert_eq!(PendingReason::from_code(code), Some(reason));
        assert_eq!(
            Verdict::from_status_with_reason("Pending", Some(code)),
            Some(Verdict::Pending)
        );
        let reasoned = ReasonedVerdict::from_status_with_reason("Pending", Some(code), "detail")
            .expect("valid Pending");
        assert_eq!(reasoned.verdict(), Verdict::Pending);
        assert_eq!(reasoned.reasons()[0].code, code);
        assert_eq!(
            unit_verdict_with_reason("Pending", Some(code)),
            Verdict::Pending
        );
        assert_eq!(
            row_unit_verdict(&json!({"status": "Pending", "reason_code": code})),
            Verdict::Pending
        );
    }

    // Bare "Pending" with no reason code fails closed to Unknown everywhere.
    assert_eq!(
        Verdict::from_status_with_reason("Pending", None),
        Some(Verdict::Unknown)
    );
    let reasoned = ReasonedVerdict::from_status_with_reason("Pending", None, "bare")
        .expect("bare Pending fails closed to Unknown");
    assert_eq!(reasoned.verdict(), Verdict::Unknown);
    assert_eq!(
        reasoned.reasons()[0].code,
        ReasonCategory::MissingPremise.as_str()
    );
    assert_eq!(unit_verdict_with_reason("Pending", None), Verdict::Unknown);
    assert_eq!(
        row_unit_verdict(&json!({"status": "Pending"})),
        Verdict::Unknown
    );
    assert_eq!(
        row_unit_verdict(&json!({"status": "Pending", "reason_code": null})),
        Verdict::Unknown
    );

    // Non-human-resolvable reason codes fail closed to Unknown on "Pending".
    for category in ReasonCategory::ALL
        .into_iter()
        .filter(|category| !category.is_human_resolvable())
    {
        let code = category.as_str();
        assert_eq!(PendingReason::from_code(code), None);
        assert_eq!(
            Verdict::from_status_with_reason("Pending", Some(code)),
            Some(Verdict::Unknown),
            "non-human-resolvable {code} must not produce Pending"
        );
        assert_eq!(
            unit_verdict_with_reason("Pending", Some(code)),
            Verdict::Unknown
        );
        assert_eq!(
            row_unit_verdict(&json!({"status": "Pending", "reason_code": code})),
            Verdict::Unknown
        );
    }

    // Unknown/fabricated reason strings also fail closed to Unknown.
    assert_eq!(
        Verdict::from_status_with_reason("Pending", Some("not-a-reason-code")),
        Some(Verdict::Unknown)
    );
    assert_eq!(
        unit_verdict_with_reason("data_only", None),
        Verdict::Safe
    );
    assert_eq!(
        unit_verdict_with_reason("gateway_failure", None),
        Verdict::Unknown
    );
    assert_eq!(Verdict::from_status_with_reason("Maybe", None), None);
}

#[test]
fn gateway_pending_diagnostics_carry_typed_pending_reasons() {
    let review_desc = review_hold::hold_description("acme_close");
    assert_eq!(
        held_call_pending_reason(&review_desc),
        Some(PendingReason::AwaitingHumanReview)
    );
    let review_kind = LegacyDiagnosticKind::Unsupported {
        description: review_desc,
    };
    assert_eq!(
        diagnostic_pending_reason(&review_kind),
        Some(PendingReason::AwaitingHumanReview)
    );
    assert_eq!(diagnostic_verdict(&review_kind), Verdict::Pending);

    let pin_desc = pin_hold::hold_description("acme_drop");
    assert_eq!(
        held_call_pending_reason(&pin_desc),
        Some(PendingReason::ContractPinMismatch)
    );
    let pin_kind = LegacyDiagnosticKind::Unsupported {
        description: pin_desc,
    };
    assert_eq!(
        diagnostic_pending_reason(&pin_kind),
        Some(PendingReason::ContractPinMismatch)
    );
    assert_eq!(diagnostic_verdict(&pin_kind), Verdict::Pending);

    // Ordinary unsupported diagnostic carries no PendingReason and is Unknown.
    let plain = LegacyDiagnosticKind::Unsupported {
        description: "unsupported inline assembly".into(),
    };
    assert_eq!(diagnostic_pending_reason(&plain), None);
    assert_eq!(diagnostic_verdict(&plain), Verdict::Unknown);
}

#[test]
fn host_verdicts_and_revision_compare_fail_closed_on_unreasoned_pending() {
    // 1. subcommand_plugins::host_verdicts preserves typed Pending and fails
    //    closed on unreasoned Pending.
    let report = json!({
        "units": [
            {
                "file": "typed.c",
                "status": "Pending",
                "reason": "1 call(s) held for a contract pin mismatch",
                "reason_code": "contract-pin-mismatch"
            },
            {
                "file": "bare.c",
                "status": "Pending",
                "reason": "forged pending without reason_code"
            },
            {
                "file": "wrong_code.c",
                "status": "Pending",
                "reason": "unsupported syntax",
                "reason_code": "unsupported-syntax"
            }
        ]
    });
    let verdicts = host_verdicts(&report).expect("parse host verdicts");
    assert_eq!(verdicts["typed.c"].verdict(), Verdict::Pending);
    assert_eq!(verdicts["bare.c"].verdict(), Verdict::Unknown);
    assert_eq!(verdicts["wrong_code.c"].verdict(), Verdict::Unknown);

    // 2. revision_compare::compare tallies and classifies unreasoned Pending
    //    units and functions as Unknown, while preserving typed Pending.
    let root = std::env::temp_dir().join(format!(
        "qcore-pending-untyped-{}-{}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&root).unwrap();

    let sidecar = json!({
        "contract_revision": {
            "source": {"revision": "test"},
            "contracts": {},
            "pinned_in_force": [],
            "pin_mismatches": [],
            "assumptions": {"flexible_trusted": [], "standing": []}
        }
    });
    let before = json!({
        "fluent_bit_revision": "rev-before",
        "units": [
            {
                "library": "lib",
                "file": "a.c",
                "status": "Safe",
                "reason_code": null,
                "functions": [
                    {"function": "f_typed", "status": "Safe", "diagnostics": []},
                    {"function": "f_bare", "status": "Safe", "diagnostics": []}
                ]
            }
        ]
    });
    let pin_desc = pin_hold::hold_description("acme_drop");
    let after = json!({
        "fluent_bit_revision": "rev-after",
        "units": [
            {
                "library": "lib",
                "file": "a.c",
                "status": "Pending",
                "reason_code": null,
                "functions": [
                    {
                        "function": "f_typed",
                        "status": "Pending",
                        "diagnostics": [
                            {"category": "unsupported", "description": pin_desc}
                        ]
                    },
                    {
                        "function": "f_bare",
                        "status": "Pending",
                        "diagnostics": []
                    }
                ]
            },
            {
                "library": "lib",
                "file": "b.c",
                "status": "Pending",
                "reason_code": "awaiting-human-review",
                "functions": []
            }
        ]
    });

    let before_path = root.join("before.json");
    let after_path = root.join("after.json");
    fs::write(&before_path, serde_json::to_vec(&before).unwrap()).unwrap();
    fs::write(
        before_path.with_extension("contracts.json"),
        serde_json::to_vec(&sidecar).unwrap(),
    )
    .unwrap();
    fs::write(&after_path, serde_json::to_vec(&after).unwrap()).unwrap();
    fs::write(
        after_path.with_extension("contracts.json"),
        serde_json::to_vec(&sidecar).unwrap(),
    )
    .unwrap();

    let compared = revision_compare::compare(&before_path, &after_path).expect("compare");
    // Unit a.c had bare Pending (reason_code: null) -> tallied as Unknown.
    // Unit b.c had typed Pending (reason_code: awaiting-human-review) -> tallied as Pending.
    assert_eq!(compared["verdicts"]["after"]["units"]["Pending"], 1);
    assert_eq!(compared["verdicts"]["after"]["units"]["Unknown"], 1);
    // f_typed has a held-call diagnostic -> Pending; f_bare has none -> Unknown.
    assert_eq!(compared["verdicts"]["after"]["functions"]["Pending"], 1);
    assert_eq!(compared["verdicts"]["after"]["functions"]["Unknown"], 1);

    let moves = compared["verdict_moves"]["coverage_lost"]
        .as_array()
        .unwrap();
    let f_typed_move = moves
        .iter()
        .find(|m| m["function"] == "f_typed")
        .expect("f_typed move");
    let f_bare_move = moves
        .iter()
        .find(|m| m["function"] == "f_bare")
        .expect("f_bare move");
    assert_eq!(f_typed_move["after"], "Pending");
    assert_eq!(f_bare_move["after"], "Unknown");

    let _ = fs::remove_dir_all(&root);
}
