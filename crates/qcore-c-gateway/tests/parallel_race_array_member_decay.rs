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

//! Integration regression tests for soundness card
//! `PARALLEL-RACE-ARRAY-MEMBER-DECAY` (`c.parallel.race.v1`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::parallel_race::{self, ParallelVerdict};
use qcore_contract::parallel_contract::{
    ParallelContractTable, builtin_parallel_contracts, load_parallel_contracts,
};

const INSPECT_QV: &str = r#"
module contract;
#import std.contract.parallel;

extern fn inspect_buf_ro(b: ptr<const, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel read_only #b;
};
"#;

const DISCIPLINES_QV: &str = r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.buf, #ctx.lock;
    quant #parallel immutable #ctx.ro_buf;
};
"#;

/// Analyzes the units, and reports the case to the lock replay.
fn analyze_c_units_parallel(
    units: &[(String, String)],
    contracts: &ParallelContractTable,
) -> parallel_race::ParallelAuditReport {
    let report = parallel_race::analyze_c_units_parallel(units, contracts);
    let source = units
        .iter()
        .map(|(name, text)| format!("// unit: {name}\n{text}"))
        .collect::<String>();
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", report.verdict),
        report
            .diagnostics
            .iter()
            .map(|one| format!("{one:?}"))
            .collect(),
    );
    report
}

fn contracts_with(extra_qv: &str) -> ParallelContractTable {
    let mut contracts = builtin_parallel_contracts().unwrap();
    if !extra_qv.is_empty() {
        let extra = load_parallel_contracts(&BTreeMap::from([(
            "extra.qv".to_owned(),
            extra_qv.to_owned(),
        )]))
        .unwrap();
        contracts.extend(extra).unwrap();
    }
    contracts
}

#[test]
fn array_member_decay_mutating_calls_and_pointer_escapes_are_caught() {
    let contracts = contracts_with(INSPECT_QV);

    let make_src = |worker_body: &str, master_body: &str| {
        format!(
            r#"
struct job {{
    int buf[16];
    int mat[4][4];
    int count;
    int *ptr;
    pthread_mutex_t lock;
}};
void *worker_fn(void *arg) {{
    struct job *ctx = arg;
    struct job *own = 0;
    int x[4];
    int dst[4];
    {worker_body}
    return 0;
}}
int run_master(struct job *ctx) {{
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    {master_body}
    pthread_join(tid, 0);
    return 0;
}}
"#
        )
    };

    // Mutating stdlib calls on decaying array members without lock -> Unsafe.
    for (stmt, master) in [
        ("memcpy(ctx->buf, x, 4);", "int v = ctx->buf[0];"),
        ("memmove(ctx->buf, x, 4);", "int v = ctx->buf[0];"),
        ("memset(ctx->buf, 0, 4);", "int v = ctx->buf[0];"),
        ("bzero(ctx->buf, 4);", "int v = ctx->buf[0];"),
        ("memcpy(ctx->mat[0], x, 4);", "int v = ctx->mat[0][0];"),
    ] {
        let report = analyze_c_units_parallel(
            &[("decay_mut.c".into(), make_src(stmt, master))],
            &contracts,
        );
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unsafe,
            "unlocked `{stmt}` beside `{master}` must be Unsafe: {:?}",
            report.diagnostics
        );
    }

    // Mutating stdlib calls under a common lock -> Safe.
    let locked_memcpy = analyze_c_units_parallel(
        &[(
            "decay_mut_locked.c".into(),
            make_src(
                "pthread_mutex_lock(&ctx->lock); memcpy(ctx->buf, x, 4); pthread_mutex_unlock(&ctx->lock);",
                "pthread_mutex_lock(&ctx->lock); int v = ctx->buf[0]; pthread_mutex_unlock(&ctx->lock);",
            ),
        )],
        &contracts,
    );
    assert_eq!(
        locked_memcpy.verdict,
        ParallelVerdict::Safe,
        "locked memcpy on array member with common lock must be Safe: {:?}",
        locked_memcpy.diagnostics
    );

    // Pointer escapes of decaying array members -> Unknown, even under lock.
    for stmt in [
        "int *q = ctx->buf; q[0] = 1;",
        "int *q; q = ctx->buf; q[0] = 1;",
        "int *q = (int *)ctx->buf; q[0] = 1;",
        "int *q = ctx->buf + 1; q[0] = 1;",
        "int *q = ctx->mat[0]; q[0] = 1;",
        "work(ctx->buf + 1);",
    ] {
        let unlocked = analyze_c_units_parallel(
            &[("decay_esc.c".into(), make_src(stmt, "int v = ctx->buf[0];"))],
            &contracts,
        );
        assert_eq!(
            unlocked.verdict,
            ParallelVerdict::Unknown,
            "unlocked escape `{stmt}` must be Unknown: {:?}",
            unlocked.diagnostics
        );

        let locked_w =
            format!("pthread_mutex_lock(&ctx->lock); {stmt} pthread_mutex_unlock(&ctx->lock);");
        let locked_m = "pthread_mutex_lock(&ctx->lock); int v = ctx->buf[0]; pthread_mutex_unlock(&ctx->lock);";
        let locked = analyze_c_units_parallel(
            &[("decay_esc_locked.c".into(), make_src(&locked_w, locked_m))],
            &contracts,
        );
        assert_eq!(
            locked.verdict,
            ParallelVerdict::Unknown,
            "locked escape `{stmt}` must stay Unknown: {:?}",
            locked.diagnostics
        );
    }

    // Unmodeled callee taking decaying array member -> Unknown without lock, Safe with lock.
    let call_unlocked = analyze_c_units_parallel(
        &[(
            "decay_call.c".into(),
            make_src("work(ctx->buf);", "int v = ctx->buf[0];"),
        )],
        &contracts,
    );
    assert_eq!(
        call_unlocked.verdict,
        ParallelVerdict::Unknown,
        "unmodeled callee taking array member without lock must be Unknown: {:?}",
        call_unlocked.diagnostics
    );
    let call_locked = analyze_c_units_parallel(
        &[(
            "decay_call_locked.c".into(),
            make_src(
                "pthread_mutex_lock(&ctx->lock); work(ctx->buf); pthread_mutex_unlock(&ctx->lock);",
                "pthread_mutex_lock(&ctx->lock); int v = ctx->buf[0]; pthread_mutex_unlock(&ctx->lock);",
            ),
        )],
        &contracts,
    );
    assert_eq!(
        call_locked.verdict,
        ParallelVerdict::Safe,
        "unmodeled callee taking array member under common lock must be Safe: {:?}",
        call_locked.diagnostics
    );

    // Race-free read-only and non-shared positive controls stay Safe.
    for stmt in [
        "int v = ctx->buf[0];",
        "int v = *ctx->buf;",
        "int v = ctx->mat[0][0];",
        "memcpy(dst, ctx->buf, 4);",
        "memcmp(ctx->buf, dst, 4);",
        "inspect_buf_ro(ctx->buf);",
        "int sz = sizeof(ctx->buf);",
        "if (ctx->buf == dst) { work(); }",
        "int v = ctx->count;",
        "work(ctx->count);",
        "int *q = ctx->ptr;",
        "memcpy(own->buf, x, 4); int *q = own->buf; q[0] = 1;",
    ] {
        let report = analyze_c_units_parallel(
            &[("decay_ro.c".into(), make_src(stmt, "int v = ctx->buf[0];"))],
            &contracts,
        );
        assert_eq!(
            report.verdict,
            ParallelVerdict::Safe,
            "read-only/local `{stmt}` must stay Safe: {:?}",
            report.diagnostics
        );
    }
}

#[test]
fn array_member_decay_works_across_typedefs_unions_and_cross_tu() {
    let contracts = contracts_with("");

    // Typedef anonymous struct + separate typedef alias + cross-TU definition.
    let header_unit = r#"
typedef struct {
    char raw[32];
    int tag;
} payload_t;
struct box {
    union {
        int slots[8];
        int single;
    };
    int (*cb)(int arg[4]);
};
typedef struct box box_t;
"#;
    let worker_unit = r#"
void *worker_payload(void *arg) {
    payload_t *p = arg;
    char tmp[8];
    memcpy(p->raw, tmp, 4);
    return 0;
}
int run_payload(payload_t *p) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_payload, p);
    char c = p->raw[0];
    pthread_join(tid, 0);
    return c;
}
"#;
    let payload_report = analyze_c_units_parallel(
        &[
            ("types.h".into(), header_unit.into()),
            ("worker.c".into(), worker_unit.into()),
        ],
        &contracts,
    );
    assert_eq!(
        payload_report.verdict,
        ParallelVerdict::Unsafe,
        "cross-TU typedef struct array decay must be caught: {:?}",
        payload_report.diagnostics
    );

    // Anonymous union inside struct via typedef alias: `slots` is an array member,
    // while function-pointer `cb` (whose param has `[4]`) is NOT an array member.
    let union_worker = r#"
void *worker_box(void *arg) {
    box_t *b = arg;
    int *q = b->slots;
    q[0] = 1;
    return 0;
}
int run_box(box_t *b) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_box, b);
    int v = b->slots[0];
    pthread_join(tid, 0);
    return v;
}
"#;
    let union_report = analyze_c_units_parallel(
        &[
            ("types.h".into(), header_unit.into()),
            ("box.c".into(), union_worker.into()),
        ],
        &contracts,
    );
    assert_eq!(
        union_report.verdict,
        ParallelVerdict::Unknown,
        "anonymous union array member escape must be Unknown: {:?}",
        union_report.diagnostics
    );
}

#[test]
fn array_member_decay_respects_disciplines_and_unknown_struct_fallback() {
    let contracts = contracts_with(DISCIPLINES_QV);

    let with_struct = |body: &str| {
        format!(
            r#"
struct job {{
    int buf[8];
    int ro_buf[8];
    pthread_mutex_t lock;
}};
void *worker_fn(void *arg) {{
    struct job *ctx = arg;
    int x[4];
    {body}
    return 0;
}}
int run_master(struct job *ctx) {{
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    pthread_join(tid, 0);
    return 0;
}}
"#
        )
    };

    // guarded_by: unlocked memcpy -> Unsafe, locked memcpy -> Safe,
    // unlocked work(ctx->buf) -> Unknown, locked work(ctx->buf) -> Safe,
    // kept address `int *q = ctx->buf` -> Unknown even under lock.
    assert_eq!(
        analyze_c_units_parallel(
            &[("g1.c".into(), with_struct("memcpy(ctx->buf, x, 4);"))],
            &contracts
        )
        .verdict,
        ParallelVerdict::Unsafe
    );
    assert_eq!(
        analyze_c_units_parallel(
            &[(
                "g2.c".into(),
                with_struct(
                    "pthread_mutex_lock(&ctx->lock); memcpy(ctx->buf, x, 4); pthread_mutex_unlock(&ctx->lock);"
                )
            )],
            &contracts
        )
        .verdict,
        ParallelVerdict::Safe
    );
    assert_eq!(
        analyze_c_units_parallel(
            &[("g3.c".into(), with_struct("work(ctx->buf);"))],
            &contracts
        )
        .verdict,
        ParallelVerdict::Unknown
    );
    assert_eq!(
        analyze_c_units_parallel(
            &[(
                "g4.c".into(),
                with_struct(
                    "pthread_mutex_lock(&ctx->lock); work(ctx->buf); pthread_mutex_unlock(&ctx->lock);"
                )
            )],
            &contracts
        )
        .verdict,
        ParallelVerdict::Safe
    );
    assert_eq!(
        analyze_c_units_parallel(
            &[(
                "g5.c".into(),
                with_struct(
                    "pthread_mutex_lock(&ctx->lock); int *q = ctx->buf; pthread_mutex_unlock(&ctx->lock);"
                )
            )],
            &contracts
        )
        .verdict,
        ParallelVerdict::Unknown
    );

    // immutable: memcpy -> Unsafe, work(ctx->ro_buf) -> Unknown, memcmp -> Safe.
    assert_eq!(
        analyze_c_units_parallel(
            &[("i1.c".into(), with_struct("memcpy(ctx->ro_buf, x, 4);"))],
            &contracts
        )
        .verdict,
        ParallelVerdict::Unsafe
    );
    assert_eq!(
        analyze_c_units_parallel(
            &[("i2.c".into(), with_struct("work(ctx->ro_buf);"))],
            &contracts
        )
        .verdict,
        ParallelVerdict::Unknown
    );
    assert_eq!(
        analyze_c_units_parallel(
            &[("i3.c".into(), with_struct("memcmp(ctx->ro_buf, x, 4);"))],
            &contracts
        )
        .verdict,
        ParallelVerdict::Safe
    );

    // Even when `struct job` is NOT defined in the TU (forward-declared only),
    // `memcpy(ctx->buf, x, 4)` and `int *q = ctx->buf` are still fail-closed (never Safe).
    let plain_contracts = contracts_with("");
    for body in ["memcpy(ctx->buf, x, 4);", "int *q = ctx->buf; q[0] = 1;"] {
        let src = format!(
            r#"
void *worker_fn(void *arg) {{
    struct job *ctx = arg;
    int x[4];
    {body}
    return 0;
}}
int run_master(struct job *ctx) {{
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    int v = ctx->buf[0];
    pthread_join(tid, 0);
    return v;
}}
"#
        );
        let report = analyze_c_units_parallel(&[("opaque.c".into(), src)], &plain_contracts);
        assert_ne!(
            report.verdict,
            ParallelVerdict::Safe,
            "opaque-struct `{body}` must fail closed (not Safe): {:?}",
            report.diagnostics
        );
    }
}

/// Every case above, replayed and pinned by `locks/parallel_race_array_member_decay.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(true) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "parallel_race_array_member_decay",
        "units",
        "inspect+disciplines",
        &verdict_lock::canonical_contracts_sha256(&[
            ("inspect.qv", INSPECT_QV),
            ("disciplines.qv", DISCIPLINES_QV),
        ]),
        &[
            (
                "array_member_decay_mutating_calls_and_pointer_escapes_are_caught",
                array_member_decay_mutating_calls_and_pointer_escapes_are_caught as fn(),
            ),
            (
                "array_member_decay_works_across_typedefs_unions_and_cross_tu",
                array_member_decay_works_across_typedefs_unions_and_cross_tu as fn(),
            ),
            (
                "array_member_decay_respects_disciplines_and_unknown_struct_fallback",
                array_member_decay_respects_disciplines_and_unknown_struct_fallback as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/parallel_race_array_member_decay.verdicts.lock"
    ));
}
