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

//! Card **RETURN-CORRELATED-WRITE-BODY-CHECK**: in a translation unit that
//! defines a function carrying `resource_on_return(OP, K, resource_written(p))`,
//! the declared written fact stands only if every modeled return exit of the
//! body in the `(OP, K)` class follows a store through `p`; otherwise it is
//! withdrawn fail-closed. External / non-defining units keep the declared fact.

#[path = "support/clang_gap.rs"]
mod clang_gap;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = r#"
module contract;

extern fn helper_eq0(ctx: ptr<mut, u8>, flag: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();
};

extern fn helper_ne_neg1(ctx: ptr<mut, u8>, flag: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(ne, -1, resource_written(out));
    ensures normal resource_return_none();
};

extern fn helper_pair(flag: i32, a: ptr<mut, u8>, b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_on_return(eq, 0, resource_written(a));
    ensures normal resource_on_return(eq, 0, resource_written(b));
    ensures normal resource_return_none();
};

extern fn inner_eq0(flag: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();
};

extern fn outer_eq0(flag: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();
};
"#;

const SINKS: &str = r#"
void sink_int(int v);
int unknown_rc(void);
int *__errno_location(void);
void fill_status(int *status_out);
void side_effect(void);
"#;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-rcw-body-check-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn review(source: &str) -> (&'static str, Vec<String>) {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "body_check.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("contracts load");
    let full = format!("{SINKS}\n{source}\n");
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source: &full,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "body_check.c",
        "options",
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let leaf = manifest
        .functions
        .iter()
        .find(|leaf| leaf.function == "subject")
        .expect("subject is reviewed");
    let messages = leaf
        .source_observations
        .iter()
        .map(|row| format!("{:?}: {}", row.kind, row.message))
        .collect::<Vec<_>>();
    let verdict = if messages.is_empty() {
        "Safe"
    } else {
        "Unknown"
    };
    verdict_lock::record_running_case(&full, verdict, messages.clone());
    (verdict, messages)
}

#[test]
fn defining_unit_valid_body_confirms_eq_zero() {
    if !clang_available() {
        return;
    }
    let (row, messages) = review(
        r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            if (flag < 0) {
                return -1;
            }
            *out = 42;
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row, "Safe", "{messages:?}");
}

#[test]
fn defining_unit_valid_body_confirms_ne_minus_one() {
    if !clang_available() {
        return;
    }
    let (row, messages) = review(
        r#"
        static int helper_ne_neg1(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            if (flag == 0) {
                return -1;
            }
            *out = flag;
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_ne_neg1(ctx, flag, &val) != -1) {
                sink_int(val);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row, "Safe", "{messages:?}");
}

#[test]
fn defining_unit_return_zero_without_write_withdraws() {
    if !clang_available() {
        return;
    }
    let (row, messages) = review(
        r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            if (flag == 0) {
                return 0;
            }
            *out = 42;
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row, "Unknown", "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("val")),
        "{messages:?}"
    );
}

#[test]
fn defining_unit_dynamic_return_without_write_withdraws() {
    if !clang_available() {
        return;
    }
    let (row, messages) = review(
        r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            if (flag == 0) {
                int rc = unknown_rc();
                return rc;
            }
            *out = 42;
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row, "Unknown", "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("val")),
        "{messages:?}"
    );
}

#[test]
fn defining_unit_other_ptr_null_branch_skipping_write_withdraws() {
    if !clang_available() {
        return;
    }
    let (row, messages) = review(
        r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)flag;
            if (ctx == 0) {
                return 0;
            }
            *out = 42;
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row, "Unknown", "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("val")),
        "{messages:?}"
    );
}

#[test]
fn defining_unit_unmodeled_control_flow_withdraws() {
    if !clang_available() {
        return;
    }
    let backward_goto_case = r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
        retry:
            if (flag == 0) {
                flag = 1;
                goto retry;
            }
            *out = 42;
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
    "#;
    let switch_case = r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            switch (flag) {
            case 0:
                *out = 1;
                return 0;
            default:
                return 0;
            }
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
    "#;
    for (label, src) in [
        ("backward_goto", backward_goto_case),
        ("switch", switch_case),
    ] {
        let (row, messages) = review(src);
        assert_eq!(row, "Unknown", "{label}: {messages:?}");
        assert!(
            messages
                .iter()
                .any(|m| m.contains("initialization of automatic") && m.contains("val")),
            "{label}: {messages:?}"
        );
    }
}

#[test]
fn defining_unit_forward_cleanup_goto_confirms_and_negative_withdraws() {
    if !clang_available() {
        return;
    }
    let positive = r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            if (flag == 0) {
                goto fail;
            }
            *out = 42;
            return 0;
        fail:
            return -1;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
    "#;
    let (row_ok, messages_ok) = review(positive);
    assert_eq!(row_ok, "Safe", "{messages_ok:?}");

    let negative = r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            if (flag == 0) {
                goto fail;
            }
            *out = 42;
            return 0;
        fail:
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
    "#;
    let (row_bad, messages_bad) = review(negative);
    assert_eq!(row_bad, "Unknown", "{messages_bad:?}");
    assert!(
        messages_bad
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("val")),
        "{messages_bad:?}"
    );
}

#[test]
fn defining_unit_branch_refined_return_var_confirms_and_negative_withdraws() {
    if !clang_available() {
        return;
    }
    let positive = r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            int rc = unknown_rc();
            if (rc != 0) {
                return rc;
            }
            if (flag == 0) {
                rc = unknown_rc();
            }
            if (rc != 0) {
                return rc;
            }
            *out = 42;
            return rc;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
    "#;
    let (row_ok, messages_ok) = review(positive);
    assert_eq!(row_ok, "Safe", "{messages_ok:?}");

    let negative = r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            (void)flag;
            int rc = unknown_rc();
            if (rc != 0) {
                rc = unknown_rc();
                return rc;
            }
            *out = 42;
            return rc;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
    "#;
    let (row_bad, messages_bad) = review(negative);
    assert_eq!(row_bad, "Unknown", "{messages_bad:?}");
    assert!(
        messages_bad
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("val")),
        "{messages_bad:?}"
    );
}

#[test]
fn defining_unit_addr_taken_status_copy_and_errno_confirms_and_negative_withdraws() {
    if !clang_available() {
        return;
    }
    let positive = r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            int errno_backup = *__errno_location();
            int result = 0;
            int result_code = 1;
            fill_status(&result);
            if (result != 0) {
                *__errno_location() = errno_backup;
                return result;
            }
            fill_status(&result_code);
            if (!result_code) {
                *out = flag;
            }
            result = result_code;
            *__errno_location() = errno_backup;
            return result;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
    "#;
    let (row_ok, messages_ok) = review(positive);
    assert_eq!(row_ok, "Safe", "{messages_ok:?}");

    let negative = r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            int result = 0;
            fill_status(&result);
            if (result != 0) {
                side_effect();
                return result;
            }
            *out = flag;
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
    "#;
    let (row_bad, messages_bad) = review(negative);
    assert_eq!(row_bad, "Unknown", "{messages_bad:?}");
    assert!(
        messages_bad
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("val")),
        "{messages_bad:?}"
    );
}

#[test]
fn defining_unit_reassigned_out_param_withdraws() {
    if !clang_available() {
        return;
    }
    let (row, messages) = review(
        r#"
        static int helper_eq0(unsigned char *ctx, int flag, int *out) {
            (void)ctx;
            int local = 0;
            if (flag == 0) {
                out = &local;
            }
            *out = 42;
            return 0;
        }
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row, "Unknown", "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("val")),
        "{messages:?}"
    );
}

#[test]
fn defining_unit_withdraws_only_unwritten_slot_in_multi_slot_decl() {
    if !clang_available() {
        return;
    }
    let (row_a, messages_a) = review(
        r#"
        static int helper_pair(int flag, int *a, int *b) {
            (void)b;
            if (flag == 0) {
                return -1;
            }
            *a = 1;
            return 0;
        }
        int subject(int flag) {
            int x;
            int y;
            if (helper_pair(flag, &x, &y) == 0) {
                sink_int(x);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row_a, "Safe", "{messages_a:?}");

    let (row_b, messages_b) = review(
        r#"
        static int helper_pair(int flag, int *a, int *b) {
            (void)b;
            if (flag == 0) {
                return -1;
            }
            *a = 1;
            return 0;
        }
        int subject(int flag) {
            int x;
            int y;
            if (helper_pair(flag, &x, &y) == 0) {
                sink_int(y);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row_b, "Unknown", "{messages_b:?}");
    assert!(
        messages_b
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("y")),
        "{messages_b:?}"
    );
}

#[test]
fn defining_unit_chained_withdrawn_helper_does_not_confirm_outer() {
    if !clang_available() {
        return;
    }
    let (row, messages) = review(
        r#"
        static int inner_eq0(int flag, int *out) {
            if (flag == 0) {
                return 0;
            }
            *out = 1;
            return 0;
        }
        static int outer_eq0(int flag, int *out) {
            int rc = inner_eq0(flag, out);
            return rc;
        }
        int subject(int flag) {
            int val;
            if (outer_eq0(flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row, "Unknown", "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("initialization of automatic") && m.contains("val")),
        "{messages:?}"
    );
}

#[test]
fn external_non_defining_unit_keeps_declared_fact() {
    if !clang_available() {
        return;
    }
    let (row, messages) = review(
        r#"
        int helper_eq0(unsigned char *ctx, int flag, int *out);
        int subject(unsigned char *ctx, int flag) {
            int val;
            if (helper_eq0(ctx, flag, &val) == 0) {
                sink_int(val);
            }
            return 0;
        }
        "#,
    );
    assert_eq!(row, "Safe", "{messages:?}");
}

/// Every case above, replayed and pinned by
/// `locks/return_correlated_write_body_check.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_correlated_write_body_check",
        "subject",
        "return_correlated_write_body_check",
        &verdict_lock::canonical_contracts_sha256(&[("body_check.qv", CONTRACTS)]),
        &[
            (
                "defining_unit_valid_body_confirms_eq_zero",
                defining_unit_valid_body_confirms_eq_zero as fn(),
            ),
            (
                "defining_unit_valid_body_confirms_ne_minus_one",
                defining_unit_valid_body_confirms_ne_minus_one as fn(),
            ),
            (
                "defining_unit_return_zero_without_write_withdraws",
                defining_unit_return_zero_without_write_withdraws as fn(),
            ),
            (
                "defining_unit_dynamic_return_without_write_withdraws",
                defining_unit_dynamic_return_without_write_withdraws as fn(),
            ),
            (
                "defining_unit_other_ptr_null_branch_skipping_write_withdraws",
                defining_unit_other_ptr_null_branch_skipping_write_withdraws as fn(),
            ),
            (
                "defining_unit_unmodeled_control_flow_withdraws",
                defining_unit_unmodeled_control_flow_withdraws as fn(),
            ),
            (
                "defining_unit_forward_cleanup_goto_confirms_and_negative_withdraws",
                defining_unit_forward_cleanup_goto_confirms_and_negative_withdraws as fn(),
            ),
            (
                "defining_unit_branch_refined_return_var_confirms_and_negative_withdraws",
                defining_unit_branch_refined_return_var_confirms_and_negative_withdraws as fn(),
            ),
            (
                "defining_unit_addr_taken_status_copy_and_errno_confirms_and_negative_withdraws",
                defining_unit_addr_taken_status_copy_and_errno_confirms_and_negative_withdraws
                    as fn(),
            ),
            (
                "defining_unit_reassigned_out_param_withdraws",
                defining_unit_reassigned_out_param_withdraws as fn(),
            ),
            (
                "defining_unit_withdraws_only_unwritten_slot_in_multi_slot_decl",
                defining_unit_withdraws_only_unwritten_slot_in_multi_slot_decl as fn(),
            ),
            (
                "defining_unit_chained_withdrawn_helper_does_not_confirm_outer",
                defining_unit_chained_withdrawn_helper_does_not_confirm_outer as fn(),
            ),
            (
                "external_non_defining_unit_keeps_declared_fact",
                external_non_defining_unit_keeps_declared_fact as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_correlated_write_body_check.verdicts.lock"
    ));
}
