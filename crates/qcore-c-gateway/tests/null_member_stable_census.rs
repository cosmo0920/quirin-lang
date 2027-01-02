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

//! Card **NULL-MEMBER-STABLE-CENSUS** (gateway rules 14x–14z):
//!
//! Verifies fail-closed enforcement of stable-member declarations across
//! intervening calls and memory stores:
//!
//! 1. Only an explicitly declared stable member (`nonnull_member(TAG, FIELD)
//!    where quant #scope [[stable]]`) whose declaration is in force (not held)
//!    retains a tested non-null fact across a call (`Safe`).
//! 2. Undeclared census-candidate sibling fields (`elems`, `partitions`,
//!    `rk_cgrp`, `broker`, `rk`) on the same struct, and the same field name
//!    (`rkb_rk`) on a different struct tag (`other_broker_s`), fail closed to
//!    `Unknown`, never `Safe`.
//! 3. A held stable declaration (`bounds_review_pending`) fails closed to
//!    `Unknown`, never `Safe`.
//! 4. A premised stable declaration (`requires resource_premise(...)`) attaches
//!    its premise to every row resting on `stable:TAG.FIELD` both in
//!    `row.premises` and as `premise:<NAME>` in `row.contract_dependencies`.
//! 5. Mutating a declared stable member (direct NULL/unproved assignment,
//!    struct copy, or `memset`) prevents `Safe` on the post-mutation dereference
//!    and records a non-discharged store in `unit.stable_stores` that withdraws
//!    the declaration (`stable_standing == "withdrawn"`).
//! 6. Non-persistable path shapes (double indirection `(*bp)->rkb_rk`,
//!    reassigned base) fail closed to `Unknown` even for a declared stable
//!    member.
//!
//! LLP64 hygiene: uses `__SIZE_TYPE__` (never plain `long`/`unsigned long` at
//! contract positions), `int`, `ptr<mut, u8>`, and `-> unit` so every fixture
//! reads identically on Linux (LP64) and Windows (LLP64).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::null_member_scope::stable_standing;
use qcore_c_gateway::null_deref::{NullFunctionRow, NullUnitReport, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_schemas::contract::ResourceContracts;

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, `int` for scalars.
const DECLARATIONS: &str = "\
struct rd_kafka_s { int id; };
struct rd_kafka_broker_s {
    struct rd_kafka_s *rkb_rk;
    struct rd_kafka_s *elems;
    struct rd_kafka_s *partitions;
    struct rd_kafka_s *rk_cgrp;
    struct rd_kafka_s *broker;
    struct rd_kafka_s *rk;
};
struct other_broker_s {
    struct rd_kafka_s *rkb_rk;
};
void nd_ping(void *p);
struct rd_kafka_broker_s *nd_make_broker(int k);
void *memset(void *s, int c, __SIZE_TYPE__ n);
";

/// Only `rd_kafka_broker_s.rkb_rk` is declared stable (unheld).
const RKB_RK_ONLY_STABLE: &str = "module contract;
extern fn nd_make_broker(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(rd_kafka_broker_s, rkb_rk) where quant #scope [[stable]];
};
";

/// `rd_kafka_broker_s.rkb_rk` declared stable with a named premise.
const RKB_RK_PREMISED_STABLE: &str = "module contract;
extern fn nd_make_broker(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(rd_kafka_broker_s, rkb_rk) where quant #scope [[stable]];
    requires resource_premise(no_plugin, #interleaved |-> #no_writes(#args));
};
";

/// `rd_kafka_broker_s.elems` declared stable but held via `bounds_review_pending`.
const ELEMS_HELD_STABLE: &str = "module contract;
extern fn nd_ping(p: ptr<mut, u8>) -> unit
contract {
    requires bounds_contract_v1;
    requires bounds_review_pending(\"census store check pending\");
    requires nonnull_member(rd_kafka_broker_s, elems) where quant #scope [[stable]];
};
";

fn load_bounds(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "stable_census.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("fixture bounds contract loads"),
        None => BoundsContracts::default(),
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn analyze(source: &str, functions: &[&str], contracts: Option<&str>) -> NullUnitReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let names = functions
        .iter()
        .map(|f| (*f).to_owned())
        .collect::<Vec<_>>();
    analyze_null_c11(
        &unit,
        &names,
        &ResourceContracts::default(),
        &load_bounds(contracts),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
}

fn row<'a>(unit: &'a NullUnitReport, name: &str) -> &'a NullFunctionRow {
    unit.row(name)
        .unwrap_or_else(|| panic!("missing row for {name}"))
}

#[test]
fn declared_rkb_rk_survives_call_while_undeclared_census_members_fail_closed() {
    if !clang_available() {
        return;
    }
    let source = "\
int use_rkb_rk(struct rd_kafka_broker_s *b) {
    if (!b || !b->rkb_rk) return 0;
    nd_ping(b);
    return b->rkb_rk->id;
}
int use_elems(struct rd_kafka_broker_s *b) {
    if (!b || !b->elems) return 0;
    nd_ping(b);
    return b->elems->id;
}
int use_partitions(struct rd_kafka_broker_s *b) {
    if (!b || !b->partitions) return 0;
    nd_ping(b);
    return b->partitions->id;
}
int use_rk_cgrp(struct rd_kafka_broker_s *b) {
    if (!b || !b->rk_cgrp) return 0;
    nd_ping(b);
    return b->rk_cgrp->id;
}
int use_broker(struct rd_kafka_broker_s *b) {
    if (!b || !b->broker) return 0;
    nd_ping(b);
    return b->broker->id;
}
int use_rk(struct rd_kafka_broker_s *b) {
    if (!b || !b->rk) return 0;
    nd_ping(b);
    return b->rk->id;
}
int use_other_tag_rkb_rk(struct other_broker_s *o) {
    if (!o || !o->rkb_rk) return 0;
    nd_ping(o);
    return o->rkb_rk->id;
}
";
    let fns = [
        "use_rkb_rk",
        "use_elems",
        "use_partitions",
        "use_rk_cgrp",
        "use_broker",
        "use_rk",
        "use_other_tag_rkb_rk",
    ];
    let unit = analyze(source, &fns, Some(RKB_RK_ONLY_STABLE));

    // Declared stable member discharges across the call.
    let rkb = row(&unit, "use_rkb_rk");
    assert_eq!(rkb.verdict, "Safe", "{rkb:#?}");
    assert!(
        rkb.contract_dependencies
            .contains(&"stable:rd_kafka_broker_s.rkb_rk".to_owned()),
        "{rkb:#?}"
    );
    assert!(
        rkb.checks.iter().any(|c| c.subject == "b->rkb_rk"
            && c.proofs
                .contains(&"result:stable:rd_kafka_broker_s.rkb_rk".to_owned())),
        "{rkb:#?}"
    );

    // Every undeclared sibling member and same-named field on a different struct tag
    // must fail closed to Unknown (never Safe).
    for (name, field) in [
        ("use_elems", "b->elems"),
        ("use_partitions", "b->partitions"),
        ("use_rk_cgrp", "b->rk_cgrp"),
        ("use_broker", "b->broker"),
        ("use_rk", "b->rk"),
        ("use_other_tag_rkb_rk", "o->rkb_rk"),
    ] {
        let r = row(&unit, name);
        assert_eq!(r.verdict, "Unknown", "{name} must fail closed: {r:#?}");
        assert!(
            r.checks
                .iter()
                .any(|c| c.subject == field && c.outcome == "candidate"),
            "{name} expected candidate check on {field}: {r:#?}"
        );
    }
}

#[test]
fn held_stable_declaration_fails_closed_to_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int use_held_elems(struct rd_kafka_broker_s *b) {
    if (!b || !b->elems) return 0;
    nd_ping(b);
    return b->elems->id;
}
";
    let unit = analyze(source, &["use_held_elems"], Some(ELEMS_HELD_STABLE));
    let r = row(&unit, "use_held_elems");
    assert_eq!(r.verdict, "Unknown", "held stable member must not be Safe: {r:#?}");
    assert!(
        !r.contract_dependencies
            .iter()
            .any(|d| d == "stable:rd_kafka_broker_s.elems"),
        "{r:#?}"
    );
}

#[test]
fn premised_stable_member_attaches_premise_to_discharged_row() {
    if !clang_available() {
        return;
    }
    let source = "\
int use_rkb_rk(struct rd_kafka_broker_s *b) {
    if (!b || !b->rkb_rk) return 0;
    nd_ping(b);
    return b->rkb_rk->id;
}
";
    let unit = analyze(source, &["use_rkb_rk"], Some(RKB_RK_PREMISED_STABLE));
    let r = row(&unit, "use_rkb_rk");
    assert_eq!(r.verdict, "Safe", "{r:#?}");
    assert!(
        r.contract_dependencies
            .contains(&"premise:no_plugin".to_owned()),
        "{r:#?}"
    );
    assert_eq!(r.premises.len(), 1, "{r:#?}");
    assert_eq!(r.premises[0].name, "no_plugin");
    assert!(
        r.premises[0]
            .through
            .contains(&"stable:rd_kafka_broker_s.rkb_rk".to_owned()),
        "{r:#?}"
    );
}

#[test]
fn mutated_stable_member_fails_deref_and_records_withdrawing_stores() {
    if !clang_available() {
        return;
    }
    let source = "\
int null_then_deref(struct rd_kafka_broker_s *b) {
    if (!b || !b->rkb_rk) return 0;
    b->rkb_rk = 0;
    return b->rkb_rk->id;
}
int unproved_then_deref(struct rd_kafka_broker_s *b, struct rd_kafka_s *maybe_rk) {
    if (!b || !b->rkb_rk) return 0;
    b->rkb_rk = maybe_rk;
    return b->rkb_rk->id;
}
void whole_copy(struct rd_kafka_broker_s *dst, struct rd_kafka_broker_s *src) {
    *dst = *src;
}
void whole_zero(struct rd_kafka_broker_s *b) {
    memset(b, 0, sizeof *b);
}
void proved_store(struct rd_kafka_broker_s *b, struct rd_kafka_s *rk) {
    if (!b || !rk) return;
    b->rkb_rk = rk;
}
void fresh_init(void) {
    struct rd_kafka_broker_s local = { .rkb_rk = 0 };
    nd_ping(&local);
}
";
    let fns = [
        "null_then_deref",
        "unproved_then_deref",
        "whole_copy",
        "whole_zero",
        "proved_store",
        "fresh_init",
    ];
    let unit = analyze(source, &fns, Some(RKB_RK_ONLY_STABLE));

    // Direct mutations never discharge to Safe.
    assert_ne!(row(&unit, "null_then_deref").verdict, "Safe");
    assert_eq!(row(&unit, "unproved_then_deref").verdict, "Unknown");

    // Every store to `rd_kafka_broker_s.rkb_rk` is recorded with its kind and outcome.
    let stores: Vec<(&str, &str, &str, &str)> = unit
        .stable_stores
        .iter()
        .map(|s| {
            (
                s.member.as_str(),
                s.function.as_str(),
                s.kind,
                s.outcome,
            )
        })
        .collect();

    assert!(
        stores.iter().any(|(m, f, k, o)| *m == "rd_kafka_broker_s.rkb_rk"
            && *f == "null_then_deref"
            && *k == "assignment"
            && (*o == "violation" || *o == "violation-reachability-unresolved")),
        "{stores:?}"
    );
    assert!(
        stores.contains(&(
            "rd_kafka_broker_s.rkb_rk",
            "unproved_then_deref",
            "assignment",
            "candidate"
        )),
        "{stores:?}"
    );
    assert!(
        stores.contains(&("rd_kafka_broker_s.rkb_rk", "whole_copy", "whole-object", "candidate")),
        "{stores:?}"
    );
    assert!(
        stores.contains(&("rd_kafka_broker_s.rkb_rk", "whole_zero", "whole-object", "candidate")),
        "{stores:?}"
    );
    assert!(
        stores.contains(&("rd_kafka_broker_s.rkb_rk", "proved_store", "assignment", "proved")),
        "{stores:?}"
    );
    assert!(
        stores.iter().any(|(m, f, k, _)| {
            *m == "rd_kafka_broker_s.rkb_rk" && *f == "fresh_init" && *k == "initializer"
        }),
        "{stores:?}"
    );

    // Count examined vs failed stores (initializer lists are fresh objects, not examined).
    let (mut examined, mut failed) = (0usize, 0usize);
    for s in &unit.stable_stores {
        if s.member != "rd_kafka_broker_s.rkb_rk" || s.kind == "initializer" {
            continue;
        }
        examined += 1;
        let discharged = matches!(s.outcome, "proved" | "moved" | "excluded");
        if s.kind == "whole-object" || !discharged {
            failed += 1;
        }
    }
    assert_eq!(examined, 5, "5 non-initializer stores expected: {stores:?}");
    assert_eq!(failed, 4, "4 non-discharged/whole-object stores expected: {stores:?}");
    assert_eq!(stable_standing(examined, failed), "withdrawn");
}

#[test]
fn non_persistable_paths_fail_closed_even_for_declared_stable_member() {
    if !clang_available() {
        return;
    }
    let source = "\
int double_indirection(struct rd_kafka_broker_s **bp) {
    if (!bp || !*bp || !(*bp)->rkb_rk) return 0;
    nd_ping(bp);
    return (*bp)->rkb_rk->id;
}
int reassigned_base(struct rd_kafka_broker_s *b) {
    if (!b || !b->rkb_rk) return 0;
    b = nd_make_broker(1);
    if (!b) return 0;
    nd_ping(b);
    return b->rkb_rk->id;
}
";
    let unit = analyze(
        source,
        &["double_indirection", "reassigned_base"],
        Some(RKB_RK_ONLY_STABLE),
    );
    assert_eq!(row(&unit, "double_indirection").verdict, "Unknown");
    assert_eq!(row(&unit, "reassigned_base").verdict, "Unknown");
}
