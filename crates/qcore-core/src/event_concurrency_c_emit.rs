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

//! Static checker and composable C11 runtime emitter for
//! [`crate::event_concurrency_refinement::EventConcurrencyRefinementType`].
//!
//! Uses [`CUnitBuilder`] and [`CHeader`] (`c_header_emit.rs`) so generated
//! C11 units compose cleanly with `array_refinement_c_emit` and
//! `value_refinement_c_emit` without duplicate `#include` directives.

use std::fmt::Write as _;

use crate::c_header_emit::{CHeader, CUnitBuilder};
use crate::event_concurrency_refinement::{
    EventConcurrencyDecision, EventConcurrencyRefinementType, EventConcurrencyVerdict,
    EventConcurrencyViolation,
};

/// Named prelude ID for [`CUnitBuilder::add_prelude`] deduplication.
pub const EVENT_CONCURRENCY_PRELUDE_ID: &str = "qcore.event_concurrency_refinement.v1";

/// Header-free C11 runtime prelude body for event-loop & coroutine concurrency
/// witnesses.
pub const EVENT_CONCURRENCY_PRELUDE_BODY: &str = r#"typedef struct {
    size_t occupied_seats;
    size_t seat_capacity;
    bool loop_live;
    bool registered;
    bool poisoned;
    uint64_t yield_epoch;
} qcore_ev_conc_state_t;

static inline void qcore_ev_conc_witness_register(qcore_ev_conc_state_t *st) {
    if (!st->loop_live || st->poisoned || st->occupied_seats >= st->seat_capacity) {
        abort();
    }
    st->occupied_seats += 1;
    st->registered = true;
}

static inline void qcore_ev_conc_witness_unregister(qcore_ev_conc_state_t *st) {
    if (!st->loop_live || st->poisoned) {
        abort();
    }
    if (st->registered) {
        if (st->occupied_seats > 0) {
            st->occupied_seats -= 1;
        }
        st->registered = false;
    }
}

static inline void qcore_ev_conc_witness_owner_free(const qcore_ev_conc_state_t *st) {
    if (st->loop_live && (st->registered || st->poisoned)) {
        abort();
    }
}

static inline void qcore_ev_conc_witness_loop_destroy(qcore_ev_conc_state_t *st) {
    if (!st->loop_live) {
        abort();
    }
    st->loop_live = false;
    st->occupied_seats = 0;
    st->registered = false;
    st->poisoned = false;
}

static inline void qcore_ev_conc_witness_coro_yield(qcore_ev_conc_state_t *st) {
    st->yield_epoch += 1;
}
"#;

/// Operations in a refined event-concurrency sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventConcurrencyOp {
    Register,
    Unregister { same_loop: bool },
    OwnerFree,
    LoopDestroy,
    CoroSwitch { in_signal_handler: bool },
    CoroDelete,
    UseBorrowedAcrossYield,
    RevalidateBorrow,
}

/// One diagnostic produced by [`check_event_concurrency_program`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventConcurrencyOpDiagnostic {
    pub step: usize,
    pub op: EventConcurrencyOp,
    pub decision: EventConcurrencyDecision,
}

/// Result of checking a sequence of [`EventConcurrencyOp`]s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventConcurrencyCheckResult {
    pub verdict: EventConcurrencyVerdict,
    pub final_state: EventConcurrencyRefinementType,
    pub diagnostics: Vec<EventConcurrencyOpDiagnostic>,
}

/// Program to check and optionally emit as C11.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventConcurrencyProgram {
    pub function_name: String,
    pub initial_state: EventConcurrencyRefinementType,
    pub ops: Vec<EventConcurrencyOp>,
}

/// Run the fail-closed abstract interpreter over `program`.
#[must_use]
pub fn check_event_concurrency_program(
    program: &EventConcurrencyProgram,
) -> EventConcurrencyCheckResult {
    let mut state = program.initial_state;
    let mut verdict = EventConcurrencyVerdict::Safe;
    let mut diagnostics = Vec::new();

    for (step, &op) in program.ops.iter().enumerate() {
        let decision = match op {
            EventConcurrencyOp::Register => {
                let (d, next) = state.check_register();
                state = next;
                d
            }
            EventConcurrencyOp::Unregister { same_loop } => {
                let (d, next) = state.check_unregister(same_loop);
                state = next;
                d
            }
            EventConcurrencyOp::OwnerFree => state.check_owner_free(),
            EventConcurrencyOp::LoopDestroy => {
                let (d, next) = state.check_loop_destroy();
                state = next;
                d
            }
            EventConcurrencyOp::CoroSwitch { in_signal_handler } => {
                let (d, next) = state.check_coro_switch(in_signal_handler);
                state = next;
                d
            }
            EventConcurrencyOp::CoroDelete => {
                let (d, next) = state.check_coro_delete();
                state = next;
                d
            }
            EventConcurrencyOp::UseBorrowedAcrossYield => state.check_yield_borrow_use(),
            EventConcurrencyOp::RevalidateBorrow => {
                state = state.revalidate_borrow();
                EventConcurrencyDecision::SAFE
            }
        };
        verdict = verdict.join(decision.verdict);
        if decision.verdict != EventConcurrencyVerdict::Safe
            || decision.violation != EventConcurrencyViolation::None
        {
            diagnostics.push(EventConcurrencyOpDiagnostic { step, op, decision });
        }
    }

    EventConcurrencyCheckResult {
        verdict,
        final_state: state,
        diagnostics,
    }
}

/// Emit a verified [`EventConcurrencyProgram`] into a composable [`CUnitBuilder`].
/// Fails closed (`Err(check_result)`) if any operation is `Unknown` or `Unsafe`.
pub fn emit_event_concurrency_into_builder(
    builder: &mut CUnitBuilder,
    program: &EventConcurrencyProgram,
) -> Result<(), Box<EventConcurrencyCheckResult>> {
    let check = check_event_concurrency_program(program);
    if check.verdict != EventConcurrencyVerdict::Safe {
        return Err(Box::new(check));
    }

    builder.include_all([
        CHeader::StdBool,
        CHeader::StdDef,
        CHeader::StdInt,
        CHeader::StdLib,
    ]);
    builder
        .add_prelude(EVENT_CONCURRENCY_PRELUDE_ID, EVENT_CONCURRENCY_PRELUDE_BODY)
        .expect("static prelude ID must not conflict");

    let mut body = String::new();
    let _ = writeln!(body, "void {}(void) {{", program.function_name);
    let _ = writeln!(
        body,
        "    qcore_ev_conc_state_t st = {{ 0, {}, true, false, false, 0 }};",
        program.initial_state.seat_capacity
    );
    for op in &program.ops {
        match op {
            EventConcurrencyOp::Register => {
                body.push_str("    qcore_ev_conc_witness_register(&st);\n");
            }
            EventConcurrencyOp::Unregister { .. } => {
                body.push_str("    qcore_ev_conc_witness_unregister(&st);\n");
            }
            EventConcurrencyOp::OwnerFree => {
                body.push_str("    qcore_ev_conc_witness_owner_free(&st);\n");
            }
            EventConcurrencyOp::LoopDestroy => {
                body.push_str("    qcore_ev_conc_witness_loop_destroy(&st);\n");
            }
            EventConcurrencyOp::CoroSwitch { .. } => {
                body.push_str("    qcore_ev_conc_witness_coro_yield(&st);\n");
            }
            EventConcurrencyOp::CoroDelete
            | EventConcurrencyOp::UseBorrowedAcrossYield
            | EventConcurrencyOp::RevalidateBorrow => {}
        }
    }
    body.push_str("}\n");
    builder.push_section(body);
    Ok(())
}

/// Standalone C11 emission helper.
pub fn emit_event_concurrency_c(
    program: &EventConcurrencyProgram,
) -> Result<String, Box<EventConcurrencyCheckResult>> {
    let mut builder = CUnitBuilder::new();
    emit_event_concurrency_into_builder(&mut builder, program)?;
    Ok(builder.render())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event_concurrency_refinement::CoroLifecycleState;

    #[test]
    fn safe_program_emits_clean_deduplicated_c11() {
        let prog = EventConcurrencyProgram {
            function_name: "ev_safe_cycle".to_owned(),
            initial_state: EventConcurrencyRefinementType::composed(
                false,
                true,
                256,
                CoroLifecycleState::Created,
            ),
            ops: vec![
                EventConcurrencyOp::Register,
                EventConcurrencyOp::CoroSwitch {
                    in_signal_handler: false,
                },
                EventConcurrencyOp::RevalidateBorrow,
                EventConcurrencyOp::UseBorrowedAcrossYield,
                EventConcurrencyOp::Unregister { same_loop: true },
                EventConcurrencyOp::OwnerFree,
                EventConcurrencyOp::LoopDestroy,
            ],
        };
        let c_code = emit_event_concurrency_c(&prog).expect("safe program must emit");
        assert_eq!(c_code.matches("#include <stddef.h>").count(), 1);
        assert_eq!(c_code.matches("#include <stdint.h>").count(), 1);
        assert!(c_code.contains("qcore_ev_conc_witness_register(&st);"));
        assert!(c_code.contains("qcore_ev_conc_witness_owner_free(&st);"));
    }

    #[test]
    fn unsafe_uaf_program_refuses_emission() {
        let prog = EventConcurrencyProgram {
            function_name: "ev_bad_uaf".to_owned(),
            initial_state: EventConcurrencyRefinementType::mk_core_loop(256),
            ops: vec![EventConcurrencyOp::Register, EventConcurrencyOp::OwnerFree],
        };
        let err = emit_event_concurrency_c(&prog).expect_err("UAF must refuse emission");
        assert_eq!(err.verdict, EventConcurrencyVerdict::Unsafe);
        assert_eq!(
            err.diagnostics[0].decision.violation,
            EventConcurrencyViolation::UseAfterRelease
        );
    }

    #[test]
    fn all_three_quirin_refinement_types_compose_without_duplicate_headers() {
        use crate::array_refinement::{ArrayExtent, ArrayIndexRefinementType, RefinementVerdict};
        use crate::value_refinement::{
            IntDomain, QuirinRefinement, QuirinRefinementKind, RefinementBase, ValueRefinementType,
        };

        let arr = ArrayIndexRefinementType::new(
            RefinementBase::range(IntDomain::U32, 0, 15),
            ArrayExtent::Const(16),
            Vec::new(),
        );
        let val = ValueRefinementType::range(IntDomain::I32, 0, 100);
        let ev = EventConcurrencyRefinementType::mk_core_loop(256);

        assert_eq!(arr.refinement_kind(), QuirinRefinementKind::ArrayIndex);
        assert_eq!(val.refinement_kind(), QuirinRefinementKind::ValueOverflow);
        assert_eq!(ev.refinement_kind(), QuirinRefinementKind::EventConcurrency);
        assert_eq!(arr.refinement_verdict(), RefinementVerdict::Safe);
        assert_eq!(val.refinement_verdict(), RefinementVerdict::Safe);
        assert_eq!(ev.refinement_verdict(), RefinementVerdict::Safe);

        let mut builder = CUnitBuilder::new();
        arr.register_c_prelude(&mut builder).unwrap();
        val.register_c_prelude(&mut builder).unwrap();
        ev.register_c_prelude(&mut builder).unwrap();
        let rendered = builder.render();
        assert_eq!(rendered.matches("#include <stddef.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdint.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdlib.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdbool.h>").count(), 1);
    }
}
