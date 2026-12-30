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

//! Card `CONF-LIFETIME-SOURCE-LOWERING` (requirement row R01): a source program
//! reaches `check_concurrent`, the generation-liveness checker, and a native
//! run's observed generation events are checked by it too.
//!
//! The admitted shape is on the scoped-task route: a creator owns one or more
//! `i32` Buffers one after another, lends each to leaf readers that run at the
//! same time, joins them and destroys the Buffer. `case.qr` lends generation 1
//! to two readers, destroys it, creates generation 2 and lends that.
//!
//! Card `CONF-LIFETIME-SOURCE-SHAPES` adds the creator's payload writes.
//! `write.qr` writes both generations before lending them and again after every
//! borrower is joined, which is when write authority is whole again.
//!
//! `move.qr` moves a Buffer into a worker that writes it and returns it, then
//! into one that destroys it, and lends a second generation afterwards. Its
//! negative sources are one edit away and are written in the tests.
//!
//! `allocate.qr` lets workers create Buffers of their own: one returns its
//! Buffer, which the creator then reads, lends and destroys, and one destroys
//! its own. The creator creates a generation of its own last.
//!
//! The five negative sources are refused twice: by the task checker, whose
//! diagnostics are unchanged, and by the liveness obligation run on the same
//! unchecked module, which is what shows the obligation decides by itself.
//!
//! The native runs place both generations at **one address**
//! (`reused_slot.h`). They say nothing about allocators, about schedules other
//! than those run, or about programs outside the shape; and a run rendered at
//! the joins is not a clock across threads.

use qcore_compiler::{CompileOptions, CompiledModule, SourceFile, compile_files};
use qcore_core::concurrency::ConcurrencyDiagnostic as Diagnostic;
use qcore_core::generation_liveness::{
    GenerationLiveness, LivenessEvidence, LivenessFact, LivenessRefusal, PathChoice,
    RefusedLivenessPath, ShapeBoundary, authority_phases, check_facts, check_module,
};
use qcore_core::task_execution::TaskModule;

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "../../tests/support/diagnostic_sink.rs"]
mod diagnostic_sink;
#[cfg(target_os = "linux")]
#[path = "../../tests/support/thread_sanitizer.rs"]
mod thread_sanitizer;

const CASE: &str = include_str!("fixtures/generation_liveness/case.qr");
const ACCESS_AFTER_DESTROY: &str =
    include_str!("fixtures/generation_liveness/access_after_destroy.qr");
const DESTROY_WITHOUT_QUIESCENCE: &str =
    include_str!("fixtures/generation_liveness/destroy_without_quiescence.qr");
const STALE_GENERATION: &str = include_str!("fixtures/generation_liveness/stale_generation.qr");
const WRITE: &str = include_str!("fixtures/generation_liveness/write.qr");
const MOVE: &str = include_str!("fixtures/generation_liveness/move.qr");
const ALLOCATE: &str = include_str!("fixtures/generation_liveness/allocate.qr");
const WRITE_WHILE_LENT: &str = include_str!("fixtures/generation_liveness/write_while_lent.qr");
const WRITE_AFTER_DESTROY: &str =
    include_str!("fixtures/generation_liveness/write_after_destroy.qr");

fn compile(source: &str) -> Result<CompiledModule, Vec<(String, String)>> {
    compile_files(
        &[SourceFile::new("case.qr", source)],
        &CompileOptions::default(),
    )
    .map_err(|errors| {
        errors
            .into_iter()
            .map(|error| (error.code.to_string(), error.message))
            .collect()
    })
}

/// The route's own lowering, before any checker.
fn lowered(source: &str) -> TaskModule {
    let parsed = qcore_frontend::frontend::parse_source_program(source).unwrap();
    let typed = qcore_frontend::frontend::elaborate_source(&parsed).unwrap();
    qcore_frontend::source_tasks::lower_source_tasks(&parsed, &typed, "main").unwrap()
}

fn liveness(module: &CompiledModule) -> &GenerationLiveness {
    module
        .checked
        .as_scoped_tasks()
        .expect("the scoped-task route")
        .generation_liveness()
}

fn evidence(module: &CompiledModule) -> &LivenessEvidence {
    match liveness(module) {
        GenerationLiveness::Checked(evidence) => evidence,
        GenerationLiveness::NotClaimed(boundary) => panic!("no liveness claim: {boundary:?}"),
    }
}

/* ------------------------------------------------- the Lean twin's vocabulary */

fn fact(symbol: &str) -> LivenessFact {
    let digits = symbol
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|digit| u64::from(digit - b'0'))
        .collect::<Vec<_>>();
    let name = symbol.trim_end_matches(|c: char| c.is_ascii_digit() || c == 'g');
    // `lend1g2` trims to `lend1`: the word is everything before the first digit.
    let word = name.split(|c: char| c.is_ascii_digit()).next().unwrap();
    match (word, digits.as_slice()) {
        ("create", &[generation]) => LivenessFact::Create {
            task: 0,
            generation,
        },
        ("create", &[task, generation]) => LivenessFact::Create { task, generation },
        ("write", &[generation]) => LivenessFact::Write {
            task: 0,
            generation,
        },
        ("write", &[task, generation]) => LivenessFact::Write { task, generation },
        ("move", &[child, generation]) => LivenessFact::Move { child, generation },
        ("back", &[child, generation]) => LivenessFact::MoveBack { child, generation },
        ("spawn", &[child]) => LivenessFact::Spawn { child },
        ("join", &[child]) => LivenessFact::Join { child },
        ("lend", &[borrower, generation]) => LivenessFact::Lend {
            borrower,
            generation,
        },
        ("read", &[task, generation]) => LivenessFact::Access { task, generation },
        ("return", &[borrower, generation]) => LivenessFact::Return {
            borrower,
            generation,
        },
        ("destroy", &[task, generation]) => LivenessFact::Destroy { task, generation },
        other => panic!("unknown Symbol `{symbol}`: {other:?}"),
    }
}

fn verdict(facts: &[LivenessFact]) -> &'static str {
    match check_facts(facts) {
        Ok(_) => "admitted",
        Err(LivenessRefusal::ReusedGeneration(_)) => "reusedGeneration",
        Err(LivenessRefusal::UncreatedGeneration(_)) => "uncreatedGeneration",
        Err(LivenessRefusal::LendOutsideWindow { .. }) => "lendOutsideWindow",
        Err(LivenessRefusal::Concurrency(_)) => "concurrencyRefused",
        Err(LivenessRefusal::UndestroyedGeneration(_)) => "undestroyedGeneration",
        Err(LivenessRefusal::IdentityOutOfRange) => "identityOutOfRange",
    }
}

const FLAGSHIP: &str = "create1 spawn1 lend1g1 spawn2 lend2g1 read0g1 read1g1 join1 return1g1 \
     read2g1 join2 return2g1 destroy0g1 create2 spawn3 lend3g2 read3g2 join3 return3g2 destroy0g2";

const WRITE_FLAGSHIP: &str = "create1 write1 spawn1 lend1g1 spawn2 lend2g1 read0g1 read1g1 join1 \
     return1g1 read2g1 join2 return2g1 write1 read0g1 destroy0g1 create2 write2 spawn3 lend3g2 \
     read3g2 join3 return3g2 write2 destroy0g2";

const MOVE_FLAGSHIP: &str = "create1 spawn1 move1g1 read1g1 write1g1 back1g1 join1 read0g1 \
     spawn2 move2g1 read2g1 destroy2g1 join2 create2 spawn3 lend3g2 read3g2 join3 return3g2 \
     destroy0g2";

fn facts_of(symbols: &str) -> Vec<LivenessFact> {
    symbols.split_whitespace().map(fact).collect()
}

fn flagship() -> Vec<LivenessFact> {
    facts_of(FLAGSHIP)
}

#[test]
fn liveness_vectors_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/generation_liveness.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.GenerationLiveness");
    let mut harness = file.harness();
    harness.assert_table(
        "decide_symbols",
        |row| {
            let facts = row
                .str_list("facts")
                .into_iter()
                .map(fact)
                .collect::<Vec<_>>();
            verdict(&facts).to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.finish();
}

/* --------------------------------------------------------- source to checker */

/// The positive control: every path of the program, the failing allocation and
/// creation branches included, is one checked trace, and the success path is
/// the fact list the Lean vector `flagship_success_path` admits.
#[test]
fn every_path_of_the_source_program_is_checked() {
    let module = compile(CASE).unwrap();
    let evidence = evidence(&module);
    let mut choices = evidence
        .paths()
        .iter()
        .map(|checked| checked.path.choices.clone())
        .collect::<Vec<_>>();
    choices.sort_by_key(|path| (path.len(), format!("{path:?}")));
    use PathChoice::{Allocation as A, Creation as C};
    assert_eq!(
        choices,
        [
            vec![A(false)],
            vec![A(true), C(false)],
            vec![A(true), C(true), C(false)],
            vec![A(true), C(true), C(true), A(false)],
            vec![A(true), C(true), C(true), A(true), C(false)],
            vec![A(true), C(true), C(true), A(true), C(true)],
        ]
    );
    let success = evidence.path_of(&flagship()).expect("the success path");
    assert_eq!(success.path.facts, flagship());
    assert_eq!(success.certificate.destroyed_resources, [1, 2]);
    assert_eq!(success.certificate.completed_tasks, [1, 2, 3]);
    for checked in evidence.paths() {
        assert_eq!(
            check_facts(&checked.path.facts).unwrap(),
            checked.certificate
        );
    }
}

fn refused(source: &str) -> Box<RefusedLivenessPath> {
    check_module(&lowered(source)).expect_err("the liveness obligation must refuse")
}

fn diagnostics(refused: &RefusedLivenessPath) -> &[Diagnostic] {
    match &refused.refusal {
        LivenessRefusal::Concurrency(diagnostics) => diagnostics,
        other => panic!("expected the concurrency checker's refusal, got {other:?}"),
    }
}

/// Negative controls. The task checker's `Q600` is what it was; the liveness
/// checker, on the same module, refuses for its own reason.
#[test]
fn access_after_destroy_is_refused_by_both_checkers() {
    assert_eq!(
        compile(ACCESS_AFTER_DESTROY).unwrap_err(),
        [(
            "Q600".to_owned(),
            "slot 4 is not an initialized owned buffer".to_owned()
        )]
    );
    let refused = refused(ACCESS_AFTER_DESTROY);
    assert!(matches!(
        diagnostics(&refused),
        [Diagnostic::DeadResource { resource: 1, .. }]
    ));
}

#[test]
fn destroy_without_quiescence_is_refused_by_both_checkers() {
    assert_eq!(
        compile(DESTROY_WITHOUT_QUIESCENCE).unwrap_err(),
        [(
            "Q600".to_owned(),
            "LoanOutstanding { resource: 1, outstanding: 512, borrowers: [3] }".to_owned()
        )]
    );
    let refused = refused(DESTROY_WITHOUT_QUIESCENCE);
    assert!(matches!(
        diagnostics(&refused),
        [Diagnostic::NonquiescentDestruction { resource: 1, .. }]
    ));
}

#[test]
fn a_stale_generation_is_refused_by_both_checkers_while_its_successor_lives() {
    assert_eq!(
        compile(STALE_GENERATION).unwrap_err(),
        [(
            "Q600".to_owned(),
            "slot 4 is not an initialized owned buffer".to_owned()
        )]
    );
    let refused = refused(STALE_GENERATION);
    // The successor exists on the refused path, and it is the old generation,
    // not the successor, that the stale read names.
    assert!(refused.path.facts.contains(&LivenessFact::Create {
        task: 0,
        generation: 2
    }));
    assert!(matches!(
        diagnostics(&refused),
        [Diagnostic::DeadResource { resource: 1, .. }]
    ));
}

/// The writing program: the same six paths, each checked, and every write is
/// on the success path. Each generation has three authority phases.
#[test]
fn every_path_of_the_writing_program_is_checked() {
    let module = compile(WRITE).unwrap();
    let evidence = evidence(&module);
    assert_eq!(evidence.paths().len(), 6);
    let facts = facts_of(WRITE_FLAGSHIP);
    let success = evidence.path_of(&facts).expect("the success path");
    assert_eq!(success.path.facts, facts);
    assert_eq!(success.certificate.completed_tasks, [1, 2, 3]);
    assert_eq!(success.certificate.destroyed_resources, [1, 2, 3, 4, 5, 6]);
    assert_eq!(
        authority_phases(&facts)
            .unwrap()
            .into_values()
            .collect::<Vec<_>>(),
        [1, 2, 1, 1, 2, 2]
    );
    // CT03's case, whose creator writes too, is inside the shape.
    let ct03 = compile(include_str!("fixtures/ct/CT03/case.qr")).unwrap();
    assert!(matches!(
        liveness(&ct03),
        GenerationLiveness::Checked(evidence) if evidence.paths().len() == 4
    ));
}

/// The generation the refused checker resource is a phase of.
fn generation_of(refused: &RefusedLivenessPath, resource: u32) -> u64 {
    authority_phases(&refused.path.facts).unwrap()[&resource]
}

#[test]
fn a_write_while_lent_is_refused_by_both_checkers() {
    assert_eq!(
        compile(WRITE_WHILE_LENT).unwrap_err(),
        [(
            "Q600".to_owned(),
            "LoanOutstanding { resource: 1, outstanding: 512, borrowers: [3] }".to_owned()
        )]
    );
    let refused = refused(WRITE_WHILE_LENT);
    match diagnostics(&refused) {
        &[Diagnostic::NonquiescentDestruction { resource, .. }] => {
            assert_eq!(generation_of(&refused, resource), 1);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_write_after_destroy_is_refused_by_both_checkers() {
    assert_eq!(
        compile(WRITE_AFTER_DESTROY).unwrap_err(),
        [(
            "Q600".to_owned(),
            "slot 4 is not an initialized owned buffer".to_owned()
        )]
    );
    let refused = refused(WRITE_AFTER_DESTROY);
    match diagnostics(&refused) {
        &[Diagnostic::DeadResource { resource, .. }] => {
            assert_eq!(generation_of(&refused, resource), 1);
        }
        other => panic!("{other:?}"),
    }
}

/// One edit of a source text or of an emitted program.
fn edited(source: &str, from: &str, to: &str) -> String {
    assert_eq!(source.matches(from).count(), 1, "edit anchor {from:?}");
    source.replace(from, to)
}

/// The moving program: each creation failure leaves the Buffer with its
/// creator, and on the success path custody goes out and back once and out for
/// good once. Every worker holds a phase of its own.
#[test]
fn every_path_of_the_moving_program_is_checked() {
    let module = compile(MOVE).unwrap();
    let evidence = evidence(&module);
    let facts = facts_of(MOVE_FLAGSHIP);
    for path in [
        "",
        "create1 destroy0g1",
        "create1 spawn1 move1g1 read1g1 write1g1 back1g1 join1 read0g1 destroy0g1",
        "create1 spawn1 move1g1 read1g1 write1g1 back1g1 join1 read0g1 spawn2 move2g1 read2g1 \
         destroy2g1 join2",
        "create1 spawn1 move1g1 read1g1 write1g1 back1g1 join1 read0g1 spawn2 move2g1 read2g1 \
         destroy2g1 join2 create2 destroy0g2",
        MOVE_FLAGSHIP,
    ] {
        assert!(evidence.path_of(&facts_of(path)).is_some(), "{path}");
    }
    assert_eq!(evidence.paths().len(), 6);
    let success = evidence.path_of(&facts).unwrap();
    assert_eq!(success.certificate.completed_tasks, [1, 2, 3]);
    // Generation 1: the creator, the first worker, the creator, the second
    // worker. Generation 2 is never moved or written and has one phase.
    assert_eq!(
        authority_phases(&facts)
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        [(1, 1), (2, 2), (3, 1), (4, 1), (5, 1)]
    );
}

const FIRST_JOIN: &str = "                let back = join move first?;\n";
const SECOND_CREATION: &str = "                        let fresh = qcore_buffer_new(42)?;\n";

/// What the creator may not do with a Buffer it has moved away. The task
/// checker refuses each for the empty slot; the liveness checker, on the same
/// module, for custody or for a destroyed generation.
#[test]
fn a_creator_use_after_a_move_is_refused_by_both_checkers() {
    let before =
        |statement: &str, anchor: &str| edited(MOVE, anchor, &format!("{statement}\n{anchor}"));
    for (source, slot, expected) in [
        (
            before("let early = qcore_buffer_read(old);", FIRST_JOIN),
            11,
            "UnauthorizedAccess",
        ),
        (
            before("let early = qcore_buffer_write(old, 5);", FIRST_JOIN),
            11,
            "UnauthorizedAccess",
        ),
        (before("drop old;", FIRST_JOIN), 11, "WrongCustodian"),
        (
            before("let late = qcore_buffer_read(back);", SECOND_CREATION),
            14,
            "DeadResource",
        ),
        (before("drop back;", SECOND_CREATION), 14, "DeadResource"),
    ] {
        assert_eq!(
            compile(&source).unwrap_err()[0],
            (
                "Q600".to_owned(),
                format!("slot {slot} is not an initialized owned buffer")
            )
        );
        let refused = refused(&source);
        assert!(
            format!("{:?}", diagnostics(&refused)[0]).starts_with(expected),
            "{expected}: {refused:?}"
        );
    }
    // The name it was moved from stands for nothing, even after the return.
    let renamed = edited(MOVE, "sink(move back)", "sink(move old)");
    assert_eq!(compile(&renamed).unwrap_err()[0].0, "Q600");
    assert_eq!(
        check_module(&lowered(&renamed)).unwrap(),
        GenerationLiveness::NotClaimed(ShapeBoundary::Entry("move of an unbound slot"))
    );
}

/// A worker that neither returns nor destroys what it was moved.
#[test]
fn a_moved_buffer_a_worker_keeps_is_refused_by_both_checkers() {
    let source = edited(MOVE, "    drop payload;\n", "");
    let errors = compile(&source).unwrap_err();
    assert_eq!(
        errors[0],
        (
            "Q600".to_owned(),
            "return/error discards a handle, unconsumed Result or owned buffer".to_owned()
        )
    );
    assert_eq!(
        refused(&source).refusal,
        LivenessRefusal::UndestroyedGeneration(1)
    );
}

/// One worker takes two Buffers, handed over in the other order than they were
/// created, with a scalar between them.
const TWO_MOVED: &str = "#import std.concurrency;
concurrency checked;
fn both(second: own<Buffer> use one, n: i32, first: own<Buffer> use one) -> own<Buffer> {
    let raised = qcore_buffer_write(first, n);
    drop second;
    return move first;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let a = qcore_buffer_new(1)?;
    match qcore_buffer_new(2) {
        Result::Ok { value: b } => {
            let n = 5;
            thread scope s {
                match spawn s both(move b, copy n, move a) {
                    Result::Ok { value: child } => {
                        let kept = join move child?;
                        let seen = qcore_buffer_read(kept);
                        drop kept;
                        return seen;
                    }
                    Result::Err { error: refused } => {
                        drop b;
                        drop a;
                        return 0;
                    }
                }
            }
        }
        Result::Err { error: shortfall } => {
            drop a;
            return 0;
        }
    }
}";

/// The identity of `task`'s n-th Buffer.
fn own(task: u64, ordinal: u64) -> u64 {
    (task << 32) + ordinal
}

/// The same facts with each generation renamed.
fn renamed(facts: &[LivenessFact], name: impl Fn(u64) -> u64) -> Vec<LivenessFact> {
    let mut facts = facts.to_vec();
    for fact in &mut facts {
        match fact {
            LivenessFact::Create { generation, .. }
            | LivenessFact::Write { generation, .. }
            | LivenessFact::Move { generation, .. }
            | LivenessFact::MoveBack { generation, .. }
            | LivenessFact::Lend { generation, .. }
            | LivenessFact::Access { generation, .. }
            | LivenessFact::Return { generation, .. }
            | LivenessFact::Destroy { generation, .. } => *generation = name(*generation),
            LivenessFact::Spawn { .. } | LivenessFact::Join { .. } => {}
        }
    }
    facts
}

/// Facts of the allocating program, whose generations the symbols number in the
/// order of their creation: 2 is the first worker's, 3 the third worker's, and
/// 1 the creator's own.
fn allocated(symbols: &str) -> Vec<LivenessFact> {
    renamed(&facts_of(symbols), |generation| match generation {
        2 => own(1, 1),
        3 => own(3, 1),
        other => other,
    })
}

const ALLOCATE_FLAGSHIP: &str = "spawn1 create1g2 write1g2 back1g2 join1 read0g2 spawn2 lend2g2 \
     read2g2 join2 return2g2 destroy0g2 spawn3 create3g3 read3g3 destroy3g3 join3 create1 \
     destroy0g1";

/// The allocating program: a path for each creation and for each allocation,
/// a worker's included, that fails. A failing worker raises, and the creator's
/// path goes on along the join's error edge.
#[test]
fn every_path_of_the_allocating_program_is_checked() {
    use PathChoice::{Allocation as A, Creation as C};
    let own_allocation =
        |task: u64, succeeded: bool| PathChoice::WorkerAllocation { task, succeeded };
    let module = compile(ALLOCATE).unwrap();
    let evidence = evidence(&module);
    let to_the_second = "spawn1 create1g2 write1g2 back1g2 join1 read0g2";
    let to_the_third = format!("{to_the_second} spawn2 lend2g2 read2g2 join2 return2g2 destroy0g2");
    let first = [C(true), own_allocation(1, true)];
    let second = [&first[..], &[C(true)]].concat();
    let third = [&second[..], &[C(true), own_allocation(3, true)]].concat();
    for (symbols, choices) in [
        (String::new(), vec![C(false)]),
        (
            "spawn1 join1".to_owned(),
            vec![C(true), own_allocation(1, false)],
        ),
        (
            format!("{to_the_second} destroy0g2"),
            [&first[..], &[C(false)]].concat(),
        ),
        (to_the_third.clone(), [&second[..], &[C(false)]].concat()),
        (
            format!("{to_the_third} spawn3 join3"),
            [&second[..], &[C(true), own_allocation(3, false)]].concat(),
        ),
        (
            format!("{to_the_third} spawn3 create3g3 read3g3 destroy3g3 join3"),
            [&third[..], &[A(false)]].concat(),
        ),
        (
            ALLOCATE_FLAGSHIP.to_owned(),
            [&third[..], &[A(true)]].concat(),
        ),
    ] {
        let path = evidence
            .path_of(&allocated(&symbols))
            .unwrap_or_else(|| panic!("{symbols}"));
        assert_eq!(path.path.choices, choices, "{symbols}");
    }
    assert_eq!(evidence.paths().len(), 7);
    let success = evidence.path_of(&allocated(ALLOCATE_FLAGSHIP)).unwrap();
    assert_eq!(success.path.facts, allocated(ALLOCATE_FLAGSHIP));
    assert_eq!(success.certificate.completed_tasks, [1, 2, 3]);
    // The creator's own generation keeps its number. The first worker's has the
    // worker's phase and then the creator's.
    assert_eq!(
        authority_phases(&success.path.facts).unwrap(),
        [(1, 1), (2, own(1, 1)), (3, own(1, 1)), (4, own(3, 1))].into()
    );
}

/// What a worker or the creator may not do with a generation the worker
/// created. The task checker refuses each, and so does the liveness checker on
/// the same module.
#[test]
fn a_misused_worker_generation_is_refused_by_both_checkers() {
    let custody = |refused: &RefusedLivenessPath, name: &str| {
        let found = format!("{:?}", diagnostics(refused)[0]);
        assert!(found.starts_with(name), "{name}: {refused:?}");
    };
    // The worker keeps it, on the path on which its allocation succeeded.
    let kept = edited(ALLOCATE, "    drop own_cell;\n", "");
    assert_eq!(compile(&kept).unwrap_err()[0].0, "Q600");
    let found = refused(&kept);
    assert_eq!(
        found.refusal,
        LivenessRefusal::UndestroyedGeneration(own(3, 1))
    );
    // The worker uses it after destroying it.
    let late = edited(
        ALLOCATE,
        "    drop own_cell;\n",
        "    drop own_cell;\n    let late = qcore_buffer_read(own_cell);\n",
    );
    assert_eq!(compile(&late).unwrap_err()[0].0, "Q600");
    custody(&refused(&late), "DeadResource");
    // The creator uses what came back after destroying it.
    const THIRD: &str = "                let third = spawn s scratch(copy seed)?;\n";
    let stale = edited(
        ALLOCATE,
        THIRD,
        &format!("                let late = qcore_buffer_read(made);\n{THIRD}"),
    );
    assert_eq!(compile(&stale).unwrap_err()[0].0, "Q600");
    custody(&refused(&stale), "DeadResource");
    // The creator destroys it while it is lent.
    const SECOND_JOIN: &str = "                let c = join move second?;\n";
    let early = edited(
        ALLOCATE,
        &format!("{SECOND_JOIN}                drop made;\n"),
        &format!("                drop made;\n{SECOND_JOIN}"),
    );
    assert_eq!(compile(&early).unwrap_err()[0].0, "Q600");
    custody(&refused(&early), "NonquiescentDestruction");
    // The creator never destroys what came back.
    let forgotten = edited(
        ALLOCATE,
        &format!("{SECOND_JOIN}                drop made;\n"),
        SECOND_JOIN,
    );
    assert_eq!(compile(&forgotten).unwrap_err()[0].0, "Q600");
    assert_eq!(
        refused(&forgotten).refusal,
        LivenessRefusal::UndestroyedGeneration(own(1, 1))
    );
}

/// A worker with a loan, two allocations and an error of its own. Its paths are
/// the reason the creator's edge after the join is followed and not guessed:
/// whichever allocation fails, the creator writes the Buffer it lent, which the
/// join must order.
#[test]
fn a_raising_worker_is_followed_along_the_joins_error_edge() {
    let module = compile(include_str!("fixtures/ct/CT16/case.qr")).unwrap();
    let evidence = evidence(&module);
    let after = "join1 return1g1 write1 read0g1 destroy0g1";
    let name = |generation| match generation {
        2 => own(1, 1),
        3 => own(1, 2),
        other => other,
    };
    for worker in [
        "read1g1 create1g2 create1g3 destroy1g3 destroy1g2",
        "read1g1 create1g2 destroy1g2",
        "read1g1",
    ] {
        let path = facts_of(&format!("create1 spawn1 lend1g1 {worker} {after}"));
        assert!(
            evidence.path_of(&renamed(&path, name)).is_some(),
            "{worker}"
        );
    }
    // No path takes the join's success edge: the worker never returns.
    assert_eq!(evidence.paths().len(), 5);
}

/// Two workers that create a Buffer each while both run, joined in the other
/// order.
const TWO_MADE: &str = "#import std.concurrency;
concurrency checked;
fn maker(seed: i32) -> own<Buffer> effects { alloc, throws<AllocError> } {
    let made = qcore_buffer_new(seed)?;
    return move made;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let seed = 7;
    thread scope s {
        match spawn s maker(copy seed) {
            Result::Ok { value: first } => {
                match spawn s maker(copy seed) {
                    Result::Ok { value: second } => {
                        match join move second {
                            Result::Ok { value: b } => {
                                match join move first {
                                    Result::Ok { value: a } => {
                                        drop a;
                                        let seen = qcore_buffer_read(b);
                                        drop b;
                                        return seen;
                                    }
                                    Result::Err { error: lost } => { drop b; raise lost; }
                                }
                            }
                            Result::Err { error: lost } => {
                                match join move first {
                                    Result::Ok { value: a } => { drop a; raise lost; }
                                    Result::Err { error: also } => { raise also; }
                                }
                            }
                        }
                    }
                    Result::Err { error: refused } => {
                        let a = join move first?;
                        drop a;
                        return 1;
                    }
                }
            }
            Result::Err { error: refused } => { return 0; }
        }
    }
}";

fn two_made_path() -> Vec<LivenessFact> {
    renamed(
        &facts_of(
            "spawn1 spawn2 create2g2 back2g2 join2 create1g1 back1g1 join1 destroy0g1 read0g2 \
             destroy0g2",
        ),
        |task| own(task, 1),
    )
}

/// Each worker counts its own Buffers, so the two identities differ whichever
/// allocates first. Both allocations may fail, apart or together.
#[test]
fn two_workers_create_apart() {
    let module = compile(TWO_MADE).unwrap();
    let evidence = evidence(&module);
    assert_eq!(evidence.paths().len(), 7);
    let path = evidence.path_of(&two_made_path()).unwrap();
    assert_eq!(path.path.facts, two_made_path());
}

const TWO_MOVED_PATH: &str = "create1 create2 spawn1 move1g1 move1g2 write1g1 destroy1g2 back1g1 \
     join1 read0g1 destroy0g1";

#[test]
fn two_buffers_moved_at_one_creation_have_one_order() {
    let module = compile(TWO_MOVED).unwrap();
    let evidence = evidence(&module);
    assert_eq!(evidence.paths().len(), 4);
    assert!(evidence.path_of(&facts_of(TWO_MOVED_PATH)).is_some());
}

/// Outside the shape nothing changes: the module is admitted as before and
/// says that no liveness claim is made.
#[test]
fn a_program_outside_the_shape_keeps_its_verdict_and_makes_no_claim() {
    // A payload write by a worker, through a range write lease.
    let leased = compile(include_str!("fixtures/ct/CT07/case.qr")).unwrap();
    assert!(matches!(
        liveness(&leased),
        GenerationLiveness::NotClaimed(ShapeBoundary::Worker(_))
    ));
    // A worker that raises an error carrying a Buffer is now admitted
    // (slice 5 of CONF-LIFETIME-SOURCE-SHAPES).
    let carrying = compile(include_str!("fixtures/ct/CT17/case.qr")).unwrap();
    assert!(matches!(
        liveness(&carrying),
        GenerationLiveness::Checked(_)
    ));
    // A worker that creates a Buffer of a typed scalar payload is now admitted
    // (slice 4 of CONF-LIFETIME-SOURCE-SHAPES).
    let typed = compile(
        "#import std.concurrency; concurrency checked;
fn worker(n: u64) -> u64 effects { alloc, throws<AllocError> } {
    let cell = qcore_buffer_new(n)?;
    drop cell;
    return n;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let x: u64 = 1;
    thread scope s {
        let child = spawn s worker(copy x)?;
        let a = join move child?;
        return 0;
    }
}",
    )
    .unwrap();
    assert!(matches!(liveness(&typed), GenerationLiveness::Checked(_)));
    // A worker returning a record stays outside the shape (NotClaimed).
    let record_worker = compile(
        "#import std.concurrency; concurrency checked;
type Pair { a: u8, b: u16 }
fn worker(a: u8, b: u16) -> Pair {
    let out = Pair { a: a, b: b };
    return out;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let seed: u8 = 1;
    let buf = qcore_buffer_new(seed)?;
    let x: u8 = 2;
    let y: u16 = 3;
    thread scope s {
        match spawn s worker(copy x, copy y) {
            Result::Ok { value: child } => {
                let p = join move child?;
                drop buf;
                return 0;
            }
            Result::Err { error: refused } => {
                drop buf;
                return 1;
            }
        }
    }
}",
    )
    .unwrap();
    assert!(matches!(
        liveness(&record_worker),
        GenerationLiveness::NotClaimed(ShapeBoundary::Worker(_))
    ));
    // A nested worker stays outside the shape (NotClaimed).
    let nested_worker = compile(
        "#import std.concurrency; concurrency checked;
fn leaf(n: u32) -> u32 {
    return n;
}
fn outer(n: u32) -> u32 effects { spawn, join, may_block } {
    thread scope inner {
        match spawn inner leaf(copy n) {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: e } => { return 0; }
        }
    }
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let seed: u32 = 9;
    let buf = qcore_buffer_new(seed)?;
    let n: u32 = 1;
    thread scope s {
        match spawn s outer(copy n) {
            Result::Ok { value: child } => {
                let v = join move child?;
                drop buf;
                return 0;
            }
            Result::Err { error: refused } => {
                drop buf;
                return 1;
            }
        }
    }
}",
    )
    .unwrap();
    assert!(matches!(
        liveness(&nested_worker),
        GenerationLiveness::NotClaimed(ShapeBoundary::Worker(_))
    ));
    // No Buffer at all.
    let scalars = compile(
        "#import std.concurrency; concurrency checked;
fn worker(n: i32) -> i32 { return n; }
fn main() -> i32 effects { spawn, join, may_block } {
    let x = 1;
    thread scope s {
        match spawn s worker(copy x) {
            Result::Ok { value: child } => { let a = join move child?; return a; }
            Result::Err { error: refused } => { return 0; }
        }
    }
}",
    )
    .unwrap();
    assert_eq!(
        *liveness(&scalars),
        GenerationLiveness::NotClaimed(ShapeBoundary::NoGeneration)
    );
}

/// The enumeration bound gives up the claim, never the check: a program with
/// too many paths is admitted without one.
#[test]
fn the_path_bound_gives_up_the_claim() {
    let program = |buffers: usize| {
        let body = (0..buffers)
            .map(|n| format!("    let b{n} = qcore_buffer_new(1)?;\n    drop b{n};\n"))
            .collect::<String>();
        format!(
            "#import std.concurrency;\nconcurrency checked;
fn main() -> i32 effects {{ alloc, throws<AllocError> }} {{\n{body}    return 0;\n}}"
        )
    };
    // One path per failing allocation, and the one where none fails.
    let within = compile(&program(100)).unwrap();
    assert_eq!(evidence(&within).paths().len(), 101);
    let beyond = compile(&program(300)).unwrap();
    assert_eq!(
        *liveness(&beyond),
        GenerationLiveness::NotClaimed(ShapeBoundary::Budget)
    );
}

/* ---------------------------------------------------------- native liveness */

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod native {
    use super::*;
    use qcore_core::generation_liveness::facts_of_trace;
    use qcore_core::task_execution::{TaskExecutionScript, execute_task_module};
    use qcore_core::task_trace_relation::{AdmittedCausalOrder, parse_observed_trace, relate};
    use std::fs;
    use std::process::{Command, Output};
    use std::sync::atomic::{AtomicU64, Ordering};

    const REUSED_SLOT: &str = include_str!("fixtures/generation_liveness/reused_slot.h");
    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn run(c_source: &str, extra: &str, sanitize: bool) -> Output {
        run_over(REUSED_SLOT, c_source, extra, sanitize)
    }

    fn run_typed(c_source: &str, extra: &str, sanitize: bool) -> Output {
        run_over_instrumented(
            REUSED_SLOT,
            &diagnostic_sink::instrument_typed(c_source, true),
            extra,
            sanitize,
        )
    }

    /// The ordinary allocator, one cell per generation.
    fn run_apart(c_source: &str) -> Output {
        run_over("", c_source, "", true)
    }

    fn run_over(allocator: &str, c_source: &str, extra: &str, sanitize: bool) -> Output {
        run_over_instrumented(
            allocator,
            &diagnostic_sink::instrument(c_source),
            extra,
            sanitize,
        )
    }

    fn run_over_instrumented(
        allocator: &str,
        instrumented_c: &str,
        extra: &str,
        sanitize: bool,
    ) -> Output {
        let directory = std::env::temp_dir().join(format!(
            "qcore-generation-liveness-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let c = directory.join("module.c");
        let header = directory.join("harness.h");
        let executable = directory.join("module");
        fs::write(&c, instrumented_c).unwrap();
        fs::write(&header, format!("{allocator}\n{extra}")).unwrap();
        let mut compiler =
            Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into()));
        compiler.args([
            "-std=c11",
            "-pthread",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-g",
            "-O0",
            "-fno-omit-frame-pointer",
        ]);
        if sanitize {
            compiler.arg("-fsanitize=address,undefined");
            #[cfg(target_os = "linux")]
            {
                let binding = directory.join("asan_pthread_binding.h");
                fs::write(&binding, thread_sanitizer::PTHREAD_BINDING).unwrap();
                compiler.arg("-include").arg(binding);
            }
        }
        if cfg!(target_os = "macos") {
            compiler.arg("-I").arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/apple-threads"
            ));
        }
        let built = compiler
            .arg("-include")
            .arg(&header)
            .arg(&c)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let output = Command::new(&executable)
            .env(
                "ASAN_OPTIONS",
                if cfg!(target_os = "macos") {
                    "detect_leaks=0:halt_on_error=1"
                } else {
                    "detect_leaks=1:halt_on_error=1"
                },
            )
            .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
            .output()
            .unwrap();
        fs::remove_dir_all(directory).unwrap();
        output
    }

    fn observed(output: &Output) -> Vec<LivenessFact> {
        let stdout = String::from_utf8(output.stdout.clone()).unwrap();
        facts_of_trace(&parse_observed_trace(&stdout).unwrap()).unwrap()
    }

    /// The allocator's own record: `(verb, generation, address)`. The harness
    /// numbers placements itself and reads the generation at release, so this
    /// does not come from the emitted program's log.
    fn placements(output: &Output) -> Vec<(String, u64, String)> {
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .filter(|line| line.starts_with("PLACE ") || line.starts_with("RELEASE "))
            .map(|line| {
                let words = line.split(' ').collect::<Vec<_>>();
                (
                    words[0].to_owned(),
                    words[1].parse().unwrap(),
                    words[2].to_owned(),
                )
            })
            .collect()
    }

    use super::edited as replaced;

    /// The emitted release of generation 1 on the success path, and the
    /// creation of generation 2 that follows it.
    const RELEASE_THEN_CREATE: &str =
        "    qcore_buffer_drop(s_4.value.buffer, s_4.value.generation, context); s_4.value.buffer = NULL;
    s_11.value.buffer = qcore_buffer_new(INT32_C(42), context);
";

    /// Generation 1 destroyed before the second reader is joined. The return's
    /// log line names the handle, and its look at the object is left out, so
    /// the only use of the dead object left is the reader's.
    fn with_early_destroy(emitted: &str) -> String {
        const COLLECT: &str = "        s_19.result = qcore_task_collect(s_7.handle);
        s_7.handle = NULL;
        qcore_diagnostic_log(QCORE_LOG_TRACE, QCORE_DIAG_TASK_RETURN, borrower, s_4.value.generation, INT64_C(0), (const char *)0);
";
        const LOOK: &str = "        if (s_4.value.buffer->generation != s_4.value.generation) qcore_diagnostic_log(QCORE_LOG_TRACE, QCORE_DIAG_TASK_RETURN, borrower, s_4.value.buffer->generation, INT64_C(0), (const char *)0);
";
        let early = replaced(
            emitted,
            &format!("{COLLECT}{LOOK}"),
            &format!(
                "        qcore_buffer_drop(s_4.value.buffer, s_4.value.generation, context);\n{COLLECT}"
            ),
        );
        replaced(
            &early,
            RELEASE_THEN_CREATE,
            "    s_4.value.buffer = NULL;
    s_11.value.buffer = qcore_buffer_new(INT32_C(42), context);
",
        )
    }

    /// The positive control, sanitized: two real generations at one address,
    /// read by real threads. The observed facts pass the liveness checker, are
    /// one of the source program's checked paths, and agree with the
    /// allocator's own record. The older F02 relation still holds beside it.
    #[test]
    fn the_native_run_is_a_checked_path_over_a_reused_address() {
        let module = compile(CASE).unwrap();
        let output = run(module.c_source.as_ref().unwrap(), "", true);
        assert!(output.status.success(), "{output:?}");

        let placed = placements(&output);
        let address = placed[0].2.clone();
        assert_eq!(
            placed,
            [("PLACE", 1), ("RELEASE", 1), ("PLACE", 2), ("RELEASE", 2)]
                .map(|(verb, generation)| (verb.to_owned(), generation, address.clone())),
            "both generations occupy one address, one after the other"
        );

        let facts = observed(&output);
        let certificate = check_facts(&facts).unwrap();
        assert_eq!(certificate.destroyed_resources, [1, 2]);
        let path = evidence(&module).path_of(&facts).expect("a checked path");
        assert_eq!(path.certificate, certificate);
        let lifetimes = facts
            .iter()
            .filter_map(|fact| match *fact {
                LivenessFact::Create { generation, .. } => Some(("PLACE", generation)),
                LivenessFact::Destroy { generation, .. } => Some(("RELEASE", generation)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            lifetimes,
            placed
                .iter()
                .map(|(verb, generation, _)| (verb.as_str(), *generation))
                .collect::<Vec<_>>()
        );

        let reference = execute_task_module(
            module.checked.as_scoped_tasks().unwrap(),
            &TaskExecutionScript::default(),
        )
        .unwrap();
        let order = AdmittedCausalOrder::derive(&reference).unwrap();
        let events = parse_observed_trace(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
        relate(&order, &events).unwrap();

        // The address is not the identity: read by address, the same clean run
        // is one lifetime created twice, and refused.
        let by_address = facts
            .iter()
            .map(|fact| match *fact {
                LivenessFact::Create { task, .. } => LivenessFact::Create {
                    task,
                    generation: 9,
                },
                LivenessFact::Write { task, .. } => LivenessFact::Write {
                    task,
                    generation: 9,
                },
                LivenessFact::Lend { borrower, .. } => LivenessFact::Lend {
                    borrower,
                    generation: 9,
                },
                LivenessFact::Access { task, .. } => LivenessFact::Access {
                    task,
                    generation: 9,
                },
                LivenessFact::Return { borrower, .. } => LivenessFact::Return {
                    borrower,
                    generation: 9,
                },
                LivenessFact::Destroy { task, .. } => LivenessFact::Destroy {
                    task,
                    generation: 9,
                },
                other => other,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            check_facts(&by_address),
            Err(LivenessRefusal::ReusedGeneration(9))
        );
    }

    /// Each creation failure takes a different real path, and each is one of
    /// the checked ones.
    #[test]
    fn native_creation_failures_take_the_other_checked_paths() {
        for (source, failing, joined, destroyed) in [
            (CASE, 1usize, vec![], vec![1]),
            (CASE, 2, vec![1], vec![1]),
            (CASE, 3, vec![1, 2], vec![1, 2]),
            // Phases: 1, then 1's lent and rewritten ones, then 2.
            (WRITE, 1, vec![], vec![1]),
            (WRITE, 2, vec![1], vec![1, 2, 3]),
            (WRITE, 3, vec![1, 2], vec![1, 2, 3, 4]),
            // Nothing moves when the creation fails: the creator destroys it.
            (MOVE, 1, vec![], vec![1]),
            (MOVE, 2, vec![1], vec![1, 2, 3]),
            (MOVE, 3, vec![1, 2], vec![1, 2, 3, 4, 5]),
        ] {
            let module = compile(source).unwrap();
            let header = format!(
                "#include <threads.h>
static int attempts = 0;
static int refuse_one_create(thrd_t *thread, thrd_start_t worker, void *argument) {{
    if (++attempts == {failing}) return thrd_error;
    return thrd_create(thread, worker, argument);
}}
#define QCORE_TASK_CREATE refuse_one_create
"
            );
            let output = run(module.c_source.as_ref().unwrap(), &header, true);
            assert!(output.status.success(), "{failing}: {output:?}");
            let facts = observed(&output);
            let path = evidence(&module)
                .path_of(&facts)
                .unwrap_or_else(|| panic!("creation {failing} left the checked paths: {facts:?}"));
            assert_eq!(path.path.choices.last(), Some(&PathChoice::Creation(false)));
            let certificate = check_facts(&facts).unwrap();
            assert_eq!(certificate.completed_tasks, joined, "{failing}");
            assert_eq!(certificate.destroyed_resources, destroyed, "{failing}");
        }
    }

    /// Native access after destroy. The observed events alone refuse it, and
    /// AddressSanitizer agrees while the cell is dead.
    #[test]
    fn a_native_access_after_destroy_is_refused() {
        let module = compile(CASE).unwrap();
        let mutant = replaced(
            module.c_source.as_ref().unwrap(),
            RELEASE_THEN_CREATE,
            "    qcore_buffer_drop(s_4.value.buffer, s_4.value.generation, context);
    (void)qcore_buffer_read(s_4.value.buffer, s_4.value.generation, context);
    s_4.value.buffer = NULL;
    s_11.value.buffer = qcore_buffer_new(INT32_C(42), context);
",
        );
        let output = run(&mutant, "", false);
        assert!(output.status.success(), "{output:?}");
        let facts = observed(&output);
        assert!(matches!(
            check_facts(&facts),
            Err(LivenessRefusal::Concurrency(diagnostics))
                if matches!(diagnostics[..], [Diagnostic::DeadResource { resource: 1, .. }])
        ));
        assert!(evidence(&module).path_of(&facts).is_none());

        let sanitized = run(&mutant, "", true);
        assert!(!sanitized.status.success());
        assert!(
            String::from_utf8_lossy(&sanitized.stderr).contains("use-after-poison"),
            "{sanitized:?}"
        );
    }

    /// Native destruction while the second reader is not joined. The run is
    /// silent: nothing in it says the reader had already finished. The ledger
    /// refuses it from the order of the events.
    #[test]
    fn a_native_destroy_without_quiescence_is_refused() {
        let module = compile(CASE).unwrap();
        let mutant = with_early_destroy(module.c_source.as_ref().unwrap());
        let output = run(&mutant, "", false);
        assert!(output.status.success(), "{output:?}");
        let facts = observed(&output);
        assert!(matches!(
            check_facts(&facts),
            Err(LivenessRefusal::Concurrency(diagnostics))
                if matches!(diagnostics[..], [Diagnostic::NonquiescentDestruction { resource: 1, .. }])
        ));
        assert!(evidence(&module).path_of(&facts).is_none());
    }

    /// Native use of a stale handle after its address was reused, sanitized.
    /// AddressSanitizer has nothing to report: the address is live again. The
    /// event names the generation the handle was given (card
    /// `CONF-LIFETIME-NATIVE-HANDLE-IDENTITY`), so the check itself refuses.
    #[test]
    fn a_native_stale_handle_after_address_reuse_is_refused() {
        let module = compile(CASE).unwrap();
        // Generation 1's slot keeps its handle past the drop.
        const KEPT: &str = "    qcore_buffer_drop(s_4.value.buffer, s_4.value.generation, context);
    s_11.value.buffer = qcore_buffer_new(INT32_C(42), context);
";
        let kept = replaced(module.c_source.as_ref().unwrap(), RELEASE_THEN_CREATE, KEPT);
        // Each emitted use of generation 2, made through the kept slot.
        let through_kept = |line: &str| {
            assert!(kept.contains(line), "mutation anchor {line:?}");
            kept.split_inclusive('\n')
                .map(|text| {
                    if text.contains(line) {
                        text.replace("s_11.value", "s_4.value")
                    } else {
                        text.to_owned()
                    }
                })
                .collect::<String>()
        };
        let read = LivenessFact::Access {
            task: 0,
            generation: 1,
        };
        for (stale, mutant) in [
            (
                read,
                replaced(
                    &kept,
                    KEPT,
                    &format!(
                        "{KEPT}    (void)qcore_buffer_read(s_4.value.buffer, s_4.value.generation, context);\n"
                    ),
                ),
            ),
            (
                fact("lend3g1"),
                through_kept("QCORE_DIAG_TASK_LOAN, s_12.handle->identity, s_11"),
            ),
            (fact("read3g1"), through_kept("captures[0] = s_11.value")),
            (
                fact("return3g1"),
                through_kept("QCORE_DIAG_TASK_RETURN, borrower, s_11"),
            ),
            (
                fact("destroy0g1"),
                through_kept("qcore_buffer_drop(s_11.value.buffer"),
            ),
        ] {
            let output = run(&mutant, "", true);
            assert!(output.status.success(), "{stale:?}: {output:?}");
            let facts = observed(&output);
            let successor = facts.iter().position(|fact| *fact == self::fact("create2"));
            let late = &facts[successor.expect("generation 2 is created")..];
            assert!(late.contains(&stale), "{stale:?}: {late:?}");
            let refusal = check_facts(&facts).expect_err("the check refuses");
            let named = match (stale, &refusal) {
                // A lend gives the new borrower authority over generation 1,
                // which makes its earlier destruction the first violation.
                (LivenessFact::Lend { .. }, LivenessRefusal::Concurrency(found)) => {
                    matches!(
                        found[..],
                        [Diagnostic::NonquiescentDestruction { resource: 1, .. }]
                    )
                }
                // The third reader was never lent generation 1.
                (LivenessFact::Return { .. }, refusal) => {
                    *refusal
                        == LivenessRefusal::LendOutsideWindow {
                            borrower: 3,
                            generation: 1,
                        }
                }
                (_, LivenessRefusal::Concurrency(found)) => {
                    matches!(found[..], [Diagnostic::DeadResource { resource: 1, .. }])
                }
                _ => false,
            };
            assert!(named, "{stale:?}: {refusal:?}");
            assert!(evidence(&module).path_of(&facts).is_none());
            if stale == read {
                // Named by the object alone, as the log was before, the same
                // read passes the check.
                let mut by_object = facts.clone();
                by_object.remove(facts.iter().rposition(|fact| *fact == stale).unwrap());
                assert!(by_object.contains(&self::fact("read0g2")));
                assert!(check_facts(&by_object).is_ok());
            }
        }
    }

    /// The other half: the right generation beside a pointer to another
    /// object. The object's own generation is logged as well.
    #[test]
    fn a_native_misdirected_pointer_is_refused() {
        let module = compile(CASE).unwrap();
        let mutant = replaced(
            module.c_source.as_ref().unwrap(),
            "s_8.value.scalar = qcore_buffer_read(s_4.value.buffer,",
            "struct qcore_buffer other = {UINT64_C(9), INT32_C(7)};
    s_8.value.scalar = qcore_buffer_read(&other,",
        );
        let output = run(&mutant, "", true);
        assert!(output.status.success(), "{output:?}");
        let facts = observed(&output);
        assert!(facts.contains(&fact("read0g1")));
        assert_eq!(
            check_facts(&facts),
            Err(LivenessRefusal::UncreatedGeneration(9))
        );
    }

    /// The first generation's last write, after both joins.
    const LAST_WRITE: &str =
        "    qcore_buffer_write(s_4.value.buffer, s_4.value.generation, INT32_C(9), context);\n";

    /// The first generation's release and the second one's creation.
    const WRITTEN_RELEASE: &str =
        "    qcore_buffer_drop(s_4.value.buffer, s_4.value.generation, context); s_4.value.buffer = NULL;
    s_14.value.buffer = qcore_buffer_new(INT32_C(42), context);
";

    /// That write moved before the second reader is joined.
    fn with_early_write(emitted: &str) -> String {
        const COLLECT: &str = "        s_25.result = qcore_task_collect(s_8.handle);\n";
        replaced(
            &replaced(emitted, LAST_WRITE, ""),
            COLLECT,
            &format!("{LAST_WRITE}{COLLECT}"),
        )
    }

    /// The writing program, sanitized: both generations at one address, each
    /// written before it is lent and after its borrowers are joined. The
    /// observed writes are part of the checked path the run took, and the F02
    /// relation, which compares the payloads, holds beside it.
    #[test]
    fn the_native_writes_are_a_checked_path_over_a_reused_address() {
        let module = compile(WRITE).unwrap();
        let output = run(module.c_source.as_ref().unwrap(), "", true);
        assert!(output.status.success(), "{output:?}");
        let placed = placements(&output);
        assert_eq!(placed.len(), 4);
        assert!(placed.iter().all(|(_, _, address)| *address == placed[0].2));

        let facts = observed(&output);
        let certificate = check_facts(&facts).unwrap();
        let path = evidence(&module).path_of(&facts).expect("a checked path");
        assert_eq!(path.path.facts, facts_of(WRITE_FLAGSHIP));
        assert_eq!(path.certificate, certificate);

        let reference = execute_task_module(
            module.checked.as_scoped_tasks().unwrap(),
            &TaskExecutionScript::default(),
        )
        .unwrap();
        let order = AdmittedCausalOrder::derive(&reference).unwrap();
        let events = parse_observed_trace(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
        relate(&order, &events).unwrap();

        // The write is what is compared: without its line the run is no path.
        let without = replaced(module.c_source.as_ref().unwrap(), LAST_WRITE, "");
        let facts = observed(&run(&without, "", true));
        assert!(check_facts(&facts).is_ok());
        assert!(evidence(&module).path_of(&facts).is_none());
    }

    /// A native write while the second reader is not joined. The run is
    /// silent; the order of its events is what refuses it.
    #[test]
    fn a_native_write_while_lent_is_refused() {
        let module = compile(WRITE).unwrap();
        let mutant = with_early_write(module.c_source.as_ref().unwrap());
        let output = run(&mutant, "", false);
        assert!(output.status.success(), "{output:?}");
        let facts = observed(&output);
        assert!(matches!(
            check_facts(&facts),
            Err(LivenessRefusal::Concurrency(diagnostics))
                if matches!(diagnostics[..], [Diagnostic::NonquiescentDestruction { .. }])
        ));
        assert!(evidence(&module).path_of(&facts).is_none());
    }

    /// A native write to the destroyed generation, refused by the observed
    /// events and reported by AddressSanitizer while the cell is dead.
    #[test]
    fn a_native_write_after_destroy_is_refused() {
        let module = compile(WRITE).unwrap();
        let mutant = replaced(
            module.c_source.as_ref().unwrap(),
            WRITTEN_RELEASE,
            &format!(
                "    qcore_buffer_drop(s_4.value.buffer, s_4.value.generation, context);
{LAST_WRITE}    s_4.value.buffer = NULL;
    s_14.value.buffer = qcore_buffer_new(INT32_C(42), context);
"
            ),
        );
        let output = run(&mutant, "", false);
        assert!(output.status.success(), "{output:?}");
        assert!(matches!(
            check_facts(&observed(&output)),
            Err(LivenessRefusal::Concurrency(diagnostics))
                if matches!(diagnostics[..], [Diagnostic::DeadResource { .. }])
        ));

        let sanitized = run(&mutant, "", true);
        assert!(!sanitized.status.success());
        let report = String::from_utf8_lossy(&sanitized.stderr);
        assert!(
            report.contains("use-after-poison") && report.contains("qcore_buffer_write"),
            "{sanitized:?}"
        );
    }

    /// A native write through a stale handle whose address the next generation
    /// took. No sanitizer can see it; the handle's own generation refuses it.
    #[test]
    fn a_native_write_through_a_stale_handle_is_refused() {
        let module = compile(WRITE).unwrap();
        let mutant = replaced(
            module.c_source.as_ref().unwrap(),
            WRITTEN_RELEASE,
            &format!(
                "    qcore_buffer_drop(s_4.value.buffer, s_4.value.generation, context);
    s_14.value.buffer = qcore_buffer_new(INT32_C(42), context);
{LAST_WRITE}    s_4.value.buffer = NULL;
"
            ),
        );
        let output = run(&mutant, "", true);
        assert!(output.status.success(), "{output:?}");
        let placed = placements(&output);
        assert!(placed.iter().all(|(_, _, address)| *address == placed[0].2));
        assert!(matches!(
            check_facts(&observed(&output)),
            Err(LivenessRefusal::Concurrency(diagnostics))
                if matches!(diagnostics[0], Diagnostic::DeadResource { .. })
        ));
    }

    /// The creator's slot after the first move, emptied by the emission.
    const EMPTIED: &str = "    s_11.value.buffer = NULL;
        goto qcore_block_3;
";

    /// The creator uses the moved Buffer while the worker has it.
    fn with_use_after_move(emitted: &str, usage: &str) -> String {
        replaced(emitted, EMPTIED, &format!("        {usage}\n{EMPTIED}"))
    }

    const EARLY_READ: &str =
        "(void)qcore_buffer_read(s_11.value.buffer, s_11.value.generation, context);";

    /// The worker's own write and the return of the Buffer it was moved.
    const WORKER_WRITE: &str =
        "    qcore_buffer_write(s_4.value.buffer, s_4.value.generation, INT32_C(8), context);\n";

    /// The moving program, sanitized. The log has no line for a move, so the
    /// check derives it from what the worker does: it writes and returns
    /// generation 1, and a second worker destroys it. The payloads agree with
    /// the F02 reference run.
    #[test]
    fn the_native_moves_are_a_checked_path_over_a_reused_address() {
        let module = compile(MOVE).unwrap();
        let output = run(module.c_source.as_ref().unwrap(), "", true);
        assert!(output.status.success(), "{output:?}");
        let placed = placements(&output);
        assert_eq!(
            placed
                .iter()
                .map(|(verb, generation, _)| (verb.as_str(), *generation))
                .collect::<Vec<_>>(),
            [("PLACE", 1), ("RELEASE", 1), ("PLACE", 2), ("RELEASE", 2)]
        );
        assert!(placed.iter().all(|(_, _, address)| *address == placed[0].2));

        let facts = observed(&output);
        let certificate = check_facts(&facts).unwrap();
        let path = evidence(&module).path_of(&facts).expect("a checked path");
        assert_eq!(path.path.facts, facts_of(MOVE_FLAGSHIP));
        assert_eq!(path.certificate, certificate);

        let reference = execute_task_module(
            module.checked.as_scoped_tasks().unwrap(),
            &TaskExecutionScript::default(),
        )
        .unwrap();
        let order = AdmittedCausalOrder::derive(&reference).unwrap();
        let events = parse_observed_trace(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
        relate(&order, &events).unwrap();

        // The worker's write is compared: without its line the run is no path.
        let without = replaced(module.c_source.as_ref().unwrap(), WORKER_WRITE, "");
        let facts = observed(&run(&without, "", true));
        assert!(check_facts(&facts).is_ok());
        assert!(evidence(&module).path_of(&facts).is_none());
    }

    /// Two Buffers moved at one creation. The derivation from the log and the
    /// source path name them in the same order.
    #[test]
    fn a_native_run_with_two_moves_is_a_checked_path() {
        let module = compile(TWO_MOVED).unwrap();
        // Both live at once, so not over the one shared cell.
        let output = run_apart(module.c_source.as_ref().unwrap());
        assert!(output.status.success(), "{output:?}");
        assert_eq!(observed(&output), facts_of(TWO_MOVED_PATH));
        assert!(evidence(&module).path_of(&observed(&output)).is_some());
    }

    /// The creator reads or writes what it has moved into a worker
    /// that has not been joined.
    #[test]
    fn a_native_creator_use_after_a_move_is_refused() {
        let module = compile(MOVE).unwrap();
        let emitted = module.c_source.as_ref().unwrap();
        for (usage, expected) in [
            (EARLY_READ, "UnauthorizedAccess"),
            (
                "qcore_buffer_write(s_11.value.buffer, s_11.value.generation, INT32_C(5), context);",
                "UnauthorizedAccess",
            ),
        ] {
            let output = run(&with_use_after_move(emitted, usage), "", false);
            assert!(output.status.success(), "{output:?}");
            let facts = observed(&output);
            match check_facts(&facts) {
                Err(LivenessRefusal::Concurrency(found)) => {
                    assert!(format!("{:?}", found[0]).starts_with(expected), "{found:?}");
                }
                other => panic!("{other:?}"),
            }
            assert!(evidence(&module).path_of(&facts).is_none());
        }
    }

    /// The creator's use of a generation the second worker has destroyed. Its
    /// slot keeps the handle past the move.
    #[test]
    fn a_native_use_after_the_worker_destroyed_is_refused() {
        let module = compile(MOVE).unwrap();
        let kept = replaced(
            module.c_source.as_ref().unwrap(),
            "    s_14.value.buffer = NULL;\n        goto qcore_block_5;\n",
            "        goto qcore_block_5;\n",
        );
        const TAKEN: &str =
            "    s_17.value = s_25.result.value; s_25.result.value.buffer = NULL;\n";
        let mutant = replaced(
            &kept,
            TAKEN,
            &format!(
                "{TAKEN}    (void)qcore_buffer_read(s_14.value.buffer, s_14.value.generation, context);\n"
            ),
        );
        let output = run(&mutant, "", false);
        assert!(output.status.success(), "{output:?}");
        let facts = observed(&output);
        assert!(matches!(
            check_facts(&facts),
            Err(LivenessRefusal::Concurrency(found))
                if matches!(found[..], [Diagnostic::DeadResource { .. }])
        ));
        let sanitized = run(&mutant, "", true);
        assert!(!sanitized.status.success());
        assert!(
            String::from_utf8_lossy(&sanitized.stderr).contains("use-after-poison"),
            "{sanitized:?}"
        );
    }

    /// The third worker is lent its Buffer. A write or a release by it is no
    /// move, and neither the run nor a sanitizer objects to the write.
    #[test]
    fn a_native_write_or_release_through_a_loan_is_refused() {
        let module = compile(MOVE).unwrap();
        const LOAN_READ: &str = "    s_10.value.scalar = qcore_buffer_read(s_9.value.buffer, s_9.value.generation, context);\n";
        for (usage, sanitize) in [
            (
                "    qcore_buffer_write(s_9.value.buffer, s_9.value.generation, INT32_C(5), context);\n",
                true,
            ),
            (
                "    qcore_buffer_event(context, 3, s_9.value.generation, 0);\n",
                true,
            ),
        ] {
            let mutant = replaced(
                module.c_source.as_ref().unwrap(),
                LOAN_READ,
                &format!("{LOAN_READ}{usage}"),
            );
            let output = run(&mutant, "", sanitize);
            assert!(output.status.success(), "{output:?}");
            let facts = observed(&output);
            assert!(!facts.contains(&fact("move3g2")), "{facts:?}");
            assert!(matches!(
                check_facts(&facts),
                Err(LivenessRefusal::Concurrency(_))
            ));
        }
    }

    /// The first worker's creation and the creator's first join.
    const MADE: &str =
        "    qcore_buffer_write(s_5.value.buffer, s_5.value.generation, INT32_C(8), context);\n";
    const FIRST_COLLECT: &str = "        s_23.result = qcore_task_collect(s_14.handle);\n";
    /// How an emitted program can hold what the language gives it no name for.
    const LEAK: &str = "#include <stdatomic.h>
struct qcore_buffer;
static _Atomic(struct qcore_buffer *) leaked;
";

    /// The first worker publishes its Buffer, and the creator uses it before
    /// the join. The load orders nothing.
    fn with_use_before_return(emitted: &str, usage: &str) -> String {
        let published = replaced(
            emitted,
            MADE,
            &format!(
                "{MADE}    atomic_store_explicit(&leaked, s_5.value.buffer, memory_order_relaxed);\n"
            ),
        );
        replaced(
            &published,
            FIRST_COLLECT,
            &format!(
                "        struct qcore_buffer *early;
        while ((early = atomic_load_explicit(&leaked, memory_order_relaxed)) == NULL) {{}}
        {usage}
{FIRST_COLLECT}"
            ),
        )
    }

    const EARLY_USE: &str = "(void)qcore_buffer_read(early, UINT64_C(4294967297), context);";

    /// The allocating program, sanitized: three generations by three tasks at
    /// one address. The first worker's is read, lent and destroyed after its
    /// return, and the identities in the log are the ones the source paths
    /// give. The payloads agree with the F02 reference run.
    #[test]
    fn the_native_worker_allocations_are_a_checked_path_over_a_reused_address() {
        let module = compile(ALLOCATE).unwrap();
        let output = run(module.c_source.as_ref().unwrap(), "", true);
        assert!(output.status.success(), "{output:?}");
        let placed = placements(&output);
        assert_eq!(
            placed
                .iter()
                .filter(|(verb, _, _)| verb == "RELEASE")
                .map(|(_, generation, _)| *generation)
                .collect::<Vec<_>>(),
            [own(1, 1), own(3, 1), 1]
        );
        assert_eq!(placed.len(), 6);
        assert!(placed.iter().all(|(_, _, address)| *address == placed[0].2));

        let facts = observed(&output);
        let certificate = check_facts(&facts).unwrap();
        let path = evidence(&module).path_of(&facts).expect("a checked path");
        assert_eq!(path.path.facts, allocated(ALLOCATE_FLAGSHIP));
        assert_eq!(path.certificate, certificate);

        let reference = execute_task_module(
            module.checked.as_scoped_tasks().unwrap(),
            &TaskExecutionScript::default(),
        )
        .unwrap();
        let order = AdmittedCausalOrder::derive(&reference).unwrap();
        let events = parse_observed_trace(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
        relate(&order, &events).unwrap();
    }

    /// Each allocation that fails, a worker's or the creator's, takes the run
    /// along another checked path.
    #[test]
    fn native_allocation_failures_take_the_other_checked_paths() {
        let module = compile(ALLOCATE).unwrap();
        for (failing, choice, joined) in [
            (
                1,
                PathChoice::WorkerAllocation {
                    task: 1,
                    succeeded: false,
                },
                vec![1],
            ),
            (
                2,
                PathChoice::WorkerAllocation {
                    task: 3,
                    succeeded: false,
                },
                vec![1, 2, 3],
            ),
            (3, PathChoice::Allocation(false), vec![1, 2, 3]),
        ] {
            let header = format!(
                "static int allocations = 0;
static void *refuse_one(size_t size) {{
    return ++allocations == {failing} ? NULL : reuse_allocate(size);
}}
#undef QCORE_BUFFER_MALLOC
#define QCORE_BUFFER_MALLOC refuse_one
"
            );
            let output = run(module.c_source.as_ref().unwrap(), &header, true);
            assert!(output.status.success(), "{failing}: {output:?}");
            let facts = observed(&output);
            let path = evidence(&module)
                .path_of(&facts)
                .unwrap_or_else(|| panic!("allocation {failing} left the paths: {facts:?}"));
            assert_eq!(path.path.choices.last(), Some(&choice));
            assert_eq!(check_facts(&facts).unwrap().completed_tasks, joined);
        }
    }

    /// The creator uses the worker's Buffer before the join. The runs are
    /// silent under AddressSanitizer: the object is alive. The log shows a
    /// worker's events at its join, so the use has no creation before it. With
    /// the worker's events put first, as they happened, the root has no
    /// authority.
    #[test]
    fn a_native_creator_use_before_the_return_is_refused() {
        let module = compile(ALLOCATE).unwrap();
        for usage in [
            EARLY_USE,
            "qcore_buffer_write(early, UINT64_C(4294967297), INT32_C(5), context);",
        ] {
            let mutant = with_use_before_return(module.c_source.as_ref().unwrap(), usage);
            let output = run(&mutant, LEAK, true);
            assert!(output.status.success(), "{output:?}");
            let mut facts = observed(&output);
            assert_eq!(
                check_facts(&facts),
                Err(LivenessRefusal::UncreatedGeneration(own(1, 1)))
            );
            assert!(evidence(&module).path_of(&facts).is_none());
            assert_eq!(facts[0], fact("spawn1"));
            let early = facts.remove(1);
            assert_eq!((early.actor(), facts[1].actor()), (0, 1));
            // Behind the creation and the worker's write.
            facts.insert(3, early);
            match check_facts(&facts) {
                Err(LivenessRefusal::Concurrency(found)) => assert!(
                    format!("{:?}", found[0]).starts_with("UnauthorizedAccess"),
                    "{found:?}"
                ),
                other => panic!("{other:?}"),
            }
        }
    }

    /// The creator uses a worker's Buffer after the worker destroyed it.
    #[test]
    fn a_native_use_of_a_generation_its_worker_destroyed_is_refused() {
        let module = compile(ALLOCATE).unwrap();
        const DROPPED: &str = "    qcore_buffer_drop(s_10.value.buffer, s_10.value.generation, context); s_10.value.buffer = NULL;\n";
        const TAKEN: &str =
            "    s_20.value = s_26.result.value; s_26.result.value.buffer = NULL;\n";
        let published = replaced(
            module.c_source.as_ref().unwrap(),
            DROPPED,
            &format!("    atomic_store(&leaked, s_10.value.buffer);\n{DROPPED}"),
        );
        let mutant = replaced(
            &published,
            TAKEN,
            &format!(
                "{TAKEN}    (void)qcore_buffer_read(atomic_load(&leaked), UINT64_C(12884901889), context);\n"
            ),
        );
        let output = run(&mutant, LEAK, false);
        assert!(output.status.success(), "{output:?}");
        let facts = observed(&output);
        assert!(matches!(
            check_facts(&facts),
            Err(LivenessRefusal::Concurrency(found))
                if matches!(found[..], [Diagnostic::DeadResource { .. }])
        ));
        let sanitized = run(&mutant, LEAK, true);
        assert!(!sanitized.status.success());
        assert!(
            String::from_utf8_lossy(&sanitized.stderr).contains("use-after-poison"),
            "{sanitized:?}"
        );
    }

    /// A worker that never releases its own Buffer. The checked paths do not
    /// hold the run, and the leak is named by the worker's generation.
    #[test]
    fn a_native_worker_that_keeps_its_buffer_is_refused() {
        let module = compile(TWO_MADE).unwrap();
        let mutant = replaced(
            module.c_source.as_ref().unwrap(),
            "    s_3.value.generation = s_3.value.buffer->generation;\n",
            "    s_3.value.generation = s_3.value.buffer->generation;
    if (context->identity == 1) { s_3.value.buffer = qcore_buffer_new(INT32_C(9), context); s_3.value.generation = s_3.value.buffer->generation; }
",
        );
        let output = run_over("", &mutant, "", false);
        assert!(output.status.success(), "{output:?}");
        let facts = observed(&output);
        assert_eq!(
            check_facts(&facts),
            Err(LivenessRefusal::UndestroyedGeneration(own(1, 1)))
        );
        assert!(evidence(&module).path_of(&facts).is_none());
    }

    /// Two workers allocate while both run. Their identities do not depend on
    /// which came first.
    #[test]
    fn a_native_run_with_two_allocating_workers_is_a_checked_path() {
        let module = compile(TWO_MADE).unwrap();
        let output = run_apart(module.c_source.as_ref().unwrap());
        assert!(output.status.success(), "{output:?}");
        assert_eq!(observed(&output), two_made_path());
        assert!(evidence(&module).path_of(&observed(&output)).is_some());
    }

    /// ThreadSanitizer over the unmodified emission, unforced and under both
    /// forced schedules, and over the early destruction as its control. These
    /// rows use the ordinary allocator, so they are about the threads and not
    /// about address reuse.
    #[cfg(target_os = "linux")]
    mod threads {
        use super::*;

        use super::super::thread_sanitizer::{Row, Sanitized, Schedule};

        fn row(tag: &str, c_source: &str, schedule: Schedule) -> Sanitized {
            Row {
                tag,
                source: &diagnostic_sink::instrument(c_source),
                schedule,
                ..Row::default()
            }
            .execute()
            .unwrap()
        }

        /// A control: a program whose race must be reported. It runs unforced,
        /// because the forcing header's own exit barrier orders one reader
        /// before the other's join, which hides the race.
        ///
        /// The second reader, the one not yet joined, is held so that its read
        /// is the last of the three. ThreadSanitizer keeps four accesses per
        /// word: when that read came first, then the entry's own, then the
        /// first reader's, it was evicted before the early write and no race
        /// was reported (20 of 20 runs in that order). Read last, it is
        /// reported on whichever side of the write it falls.
        fn control(tag: &str, c_source: &str) -> Sanitized {
            Row {
                tag,
                source: &diagnostic_sink::instrument(c_source),
                hold: Some((2, 100)),
                ..Row::default()
            }
            .execute()
            .unwrap()
        }

        #[test]
        fn the_readers_and_the_destruction_do_not_race() {
            let module = compile(CASE).unwrap();
            let emitted = module.c_source.as_ref().unwrap();
            for schedule in Schedule::ALL {
                let run = row("liveness-case", emitted, schedule);
                assert_eq!((run.races, run.clean), (0, true), "{}", run.stderr);
                let facts = facts_of_trace(&parse_observed_trace(&run.stdout).unwrap()).unwrap();
                assert!(check_facts(&facts).is_ok());
                assert!(evidence(&module).path_of(&facts).is_some());
            }
            // Whichever side runs first, the detector names the reader's own
            // read.
            let run = control("liveness-early-destroy", &with_early_destroy(emitted));
            assert!(!run.clean, "{}", run.stderr);
            assert!(run.stderr.contains("qcore_buffer_read"), "{}", run.stderr);
        }

        #[test]
        fn the_readers_and_the_writes_do_not_race() {
            let module = compile(WRITE).unwrap();
            let emitted = module.c_source.as_ref().unwrap();
            for schedule in Schedule::ALL {
                let run = row("liveness-write", emitted, schedule);
                assert_eq!((run.races, run.clean), (0, true), "{}", run.stderr);
                let facts = facts_of_trace(&parse_observed_trace(&run.stdout).unwrap()).unwrap();
                assert!(check_facts(&facts).is_ok());
                assert!(evidence(&module).path_of(&facts).is_some());
            }
            let run = control("liveness-early-write", &with_early_write(emitted));
            assert!(!run.clean, "{}", run.stderr);
            assert!(
                run.stderr.contains("qcore_buffer_read")
                    && run.stderr.contains("qcore_buffer_write"),
                "{}",
                run.stderr
            );
        }

        #[test]
        fn the_moved_buffer_does_not_race() {
            let module = compile(MOVE).unwrap();
            let emitted = module.c_source.as_ref().unwrap();
            for schedule in Schedule::ALL {
                let run = row("liveness-move", emitted, schedule);
                assert_eq!((run.races, run.clean), (0, true), "{}", run.stderr);
                let facts = facts_of_trace(&parse_observed_trace(&run.stdout).unwrap()).unwrap();
                assert!(check_facts(&facts).is_ok());
                assert!(evidence(&module).path_of(&facts).is_some());
            }
            // The creator's read and the worker's write have no order.
            let run = control(
                "liveness-use-after-move",
                &with_use_after_move(emitted, EARLY_READ),
            );
            assert!(!run.clean, "{}", run.stderr);
            assert!(
                run.stderr.contains("qcore_buffer_read")
                    && run.stderr.contains("qcore_buffer_write"),
                "{}",
                run.stderr
            );
        }

        #[test]
        fn the_worker_allocations_do_not_race() {
            for (tag, source) in [("liveness-allocate", ALLOCATE), ("liveness-two", TWO_MADE)] {
                let module = compile(source).unwrap();
                let emitted = module.c_source.as_ref().unwrap();
                for schedule in Schedule::ALL {
                    let run = row(tag, emitted, schedule);
                    assert_eq!((run.races, run.clean), (0, true), "{}", run.stderr);
                    let facts =
                        facts_of_trace(&parse_observed_trace(&run.stdout).unwrap()).unwrap();
                    assert!(check_facts(&facts).is_ok());
                    assert!(evidence(&module).path_of(&facts).is_some());
                }
            }
            // The creator's read and the worker's creation have no order.
            let module = compile(ALLOCATE).unwrap();
            let early = with_use_before_return(module.c_source.as_ref().unwrap(), EARLY_USE);
            let run = control("liveness-use-before-return", &format!("{LEAK}{early}"));
            assert!(!run.clean, "{}", run.stderr);
            assert!(
                run.stderr.contains("qcore_buffer_read") && run.stderr.contains("qcore_buffer_new"),
                "{}",
                run.stderr
            );
        }
    }

    #[test]
    fn typed_scalar_payloads_native_run_is_a_checked_path_over_reused_address() {
        use qcore_core::generation_liveness::facts_of_rendered_trace;

        let module = compile(TYPED_SCALAR_PAYLOADS).unwrap();
        let output = run_typed(module.c_source.as_ref().unwrap(), "", true);
        assert!(output.status.success(), "{output:?}");

        let stdout = String::from_utf8(output.stdout.clone()).unwrap();
        let facts = facts_of_rendered_trace(&stdout).unwrap();
        let certificate = check_facts(&facts).unwrap();
        let path = evidence(&module).path_of(&facts).expect("a checked path");
        assert_eq!(path.certificate, certificate);
    }
}

/* ------------------------------------------- slice 4: typed scalar payloads */

const TYPED_SCALAR_PAYLOADS: &str = r#"#import std.concurrency;
concurrency checked;

fn reader_u64(b: borrow<Buffer<u64>>) -> u64 {
    let v = qcore_buffer_read(b);
    return v;
}

fn writer_bool(b: own<Buffer<bool>> use one) -> own<Buffer<bool>> {
    let next: bool = false;
    let u = qcore_buffer_write(b, next);
    let v = qcore_buffer_read(b);
    return move b;
}

fn maker_u8(seed: u8) -> own<Buffer<u8>> effects { alloc, throws<AllocError> } {
    let cell = qcore_buffer_new(seed)?;
    let next: u8 = 99;
    let u = qcore_buffer_write(cell, next);
    return move cell;
}

fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let seed64: u64 = 42;
    let b64 = qcore_buffer_new(seed64)?;
    let next64: u64 = 100;
    let w64 = qcore_buffer_write(b64, next64);
    thread scope s {
        match spawn s reader_u64(read b64 share 512) {
            Result::Ok { value: h1 } => {
                let r1 = join move h1?;
                drop b64;
                let seedb: bool = true;
                let bb = qcore_buffer_new(seedb)?;
                match spawn s writer_bool(move bb) {
                    Result::Ok { value: h2 } => {
                        let bb_back = join move h2?;
                        let vb = qcore_buffer_read(bb_back);
                        drop bb_back;
                        let seed8: u8 = 7;
                        let h3 = spawn s maker_u8(copy seed8)?;
                        let b8 = join move h3?;
                        let v8 = qcore_buffer_read(b8);
                        drop b8;
                        return 0;
                    }
                    Result::Err { error: e2 } => {
                        drop bb;
                        return 2;
                    }
                }
            }
            Result::Err { error: e1 } => {
                drop b64;
                return 1;
            }
        }
    }
}
"#;

#[test]
fn typed_scalar_payloads_are_checked_on_every_path() {
    let module = compile(TYPED_SCALAR_PAYLOADS).unwrap();
    let ev = evidence(&module);
    assert!(!ev.paths().is_empty());
    for checked in ev.paths() {
        assert_eq!(
            check_facts(&checked.path.facts).unwrap(),
            checked.certificate
        );
    }

    // Also verify u16, u32, i64, and f64 payloads are admitted.
    for (ty, literal) in [("u16", "1"), ("u32", "2"), ("i64", "3"), ("f64", "1.5")] {
        let source = format!(
            "#import std.concurrency; concurrency checked;
fn read_val(b: borrow<Buffer<{ty}>>) -> {ty} {{ let v = qcore_buffer_read(b); return v; }}
fn main() -> i32 effects {{ alloc, throws<AllocError>, spawn, join, may_block }} {{
    let seed: {ty} = {literal};
    let buf = qcore_buffer_new(seed)?;
    thread scope s {{
        match spawn s read_val(read buf share 512) {{
            Result::Ok {{ value: h }} => {{ let r = join move h?; drop buf; return 0; }}
            Result::Err {{ error: e }} => {{ drop buf; return 1; }}
        }}
    }}
}}"
        );
        let compiled = compile(&source).unwrap();
        let ev_ty = evidence(&compiled);
        assert!(!ev_ty.paths().is_empty(), "expected paths for {ty}");
        for checked in ev_ty.paths() {
            assert_eq!(
                check_facts(&checked.path.facts).unwrap(),
                checked.certificate
            );
        }
    }
}

#[test]
fn typed_scalar_payload_negative_controls_are_refused_by_both_checkers() {
    // 1. Typed u64 read after destroy -> DeadResource.
    let u64_uaf = "#import std.concurrency; concurrency checked;
fn main() -> i32 effects { alloc, throws<AllocError> } {
    let seed: u64 = 7;
    let b = qcore_buffer_new(seed)?;
    drop b;
    let stale = qcore_buffer_read(b);
    return 0;
}";
    assert!(
        compile(u64_uaf)
            .unwrap_err()
            .iter()
            .any(|(c, _)| c == "Q600")
    );
    let ref_uaf = refused(u64_uaf);
    assert!(matches!(
        diagnostics(&ref_uaf),
        [Diagnostic::DeadResource { resource: 1, .. }]
    ));

    // 2. Typed u8 destroy without quiescence while lent -> NonquiescentDestruction.
    let u8_nonquiescent = "#import std.concurrency; concurrency checked;
fn reader(r: borrow<Buffer<u8>>) -> u8 {
    let v = qcore_buffer_read(r);
    return v;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let seed: u8 = 5;
    let b = qcore_buffer_new(seed)?;
    thread scope s {
        match spawn s reader(read b share 512) {
            Result::Ok { value: h } => {
                drop b;
                let v = join move h?;
                return 0;
            }
            Result::Err { error: e } => {
                drop b;
                return 1;
            }
        }
    }
}";
    assert!(
        compile(u8_nonquiescent)
            .unwrap_err()
            .iter()
            .any(|(c, _)| c == "Q600")
    );
    let ref_nq = refused(u8_nonquiescent);
    assert!(matches!(
        diagnostics(&ref_nq),
        [Diagnostic::NonquiescentDestruction { resource: 1, .. }]
    ));

    // 3. Typed bool worker creates a Buffer and never drops or returns it -> UndestroyedGeneration.
    let bool_leak = "#import std.concurrency; concurrency checked;
fn leaker(seed: bool) -> bool effects { alloc, throws<AllocError> } {
    let cell = qcore_buffer_new(seed)?;
    return seed;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let seed: bool = true;
    thread scope s {
        let h = spawn s leaker(copy seed)?;
        let r = join move h?;
        return 0;
    }
}";
    assert!(
        compile(bool_leak)
            .unwrap_err()
            .iter()
            .any(|(c, _)| c == "Q600")
    );
    let ref_leak = refused(bool_leak);
    assert!(matches!(
        ref_leak.refusal,
        LivenessRefusal::UndestroyedGeneration(_)
    ));
}

/* --------------------- slice 5: error-carrying Buffers & value computations */

#[test]
fn error_carrying_buffer_ct17_is_checked_on_every_path() {
    use qcore_core::generation_liveness::facts_of_trace;
    use qcore_core::task_execution::{
        TaskExecutionScript, execute_task_module_with_worker_allocations,
    };
    use qcore_core::task_trace_relation::reference_trace;

    let module = compile(include_str!("fixtures/ct/CT17/case.qr")).unwrap();
    let ev = evidence(&module);
    // Paths:
    // 1. main alloc fails
    // 2. main alloc succeeds, spawn fails
    // 3. worker alloc 1 fails -> raises Recovery::Failed(payload)
    // 4. worker alloc 1 succeeds, alloc 2 fails -> drops first, raises Recovery::Failed(payload)
    // 5. worker alloc 1 & 2 succeed -> drops payload/first/second, returns seen
    assert_eq!(ev.paths().len(), 5);
    for checked in ev.paths() {
        assert_eq!(
            check_facts(&checked.path.facts).unwrap(),
            checked.certificate
        );
    }

    // Verify all three worker execution outcomes match a checked path.
    let checked_tasks = module.checked.as_scoped_tasks().unwrap();
    for worker_allocs in [vec![true, true], vec![true, false], vec![false]] {
        let obs = execute_task_module_with_worker_allocations(
            checked_tasks,
            &TaskExecutionScript::default(),
            &[(1, worker_allocs)].into_iter().collect(),
        )
        .unwrap();
        let trace = reference_trace(&obs).unwrap();
        let facts = facts_of_trace(&trace).unwrap();
        let cert = check_facts(&facts).unwrap();
        let path = ev.path_of(&facts).expect("a checked path of CT17");
        assert_eq!(path.certificate, cert);
    }
}

#[test]
fn error_carrying_buffer_negative_controls_are_refused_by_both_checkers() {
    // 1. Creator receives error-carried Buffer and reads it after drop -> DeadResource.
    let uaf_after_recover = r#"#import std.concurrency;
concurrency checked;
error Recovery { Failed(own<Buffer>); }
fn worker(payload: own<Buffer> use one) -> i32 effects { throws<Recovery> } {
    raise Recovery::Failed(payload);
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let buffer = qcore_buffer_new(42)?;
    thread scope s {
        match spawn s worker(move buffer) {
            Result::Ok { value: handle } => {
                match join move handle {
                    Result::Ok { value: seen } => { return seen; }
                    Result::Err { error: failure } => {
                        let recovered = qcore_error_payload(failure);
                        drop recovered;
                        let stale = qcore_buffer_read(recovered);
                        return stale;
                    }
                }
            }
            Result::Err { error: refused } => { drop buffer; return 0; }
        }
    }
}"#;
    assert!(
        compile(uaf_after_recover)
            .unwrap_err()
            .iter()
            .any(|(c, _)| c == "Q600")
    );
    let ref_uaf = refused(uaf_after_recover);
    assert!(matches!(
        diagnostics(&ref_uaf),
        [Diagnostic::DeadResource { .. }]
    ));

    // 2. Creator receives error-carried Buffer and forgets to extract/drop it -> UndestroyedGeneration.
    let leak_error_payload = r#"#import std.concurrency;
concurrency checked;
error Recovery { Failed(own<Buffer>); }
fn worker(payload: own<Buffer> use one) -> i32 effects { throws<Recovery> } {
    raise Recovery::Failed(payload);
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let buffer = qcore_buffer_new(42)?;
    thread scope s {
        match spawn s worker(move buffer) {
            Result::Ok { value: handle } => {
                match join move handle {
                    Result::Ok { value: seen } => { return seen; }
                    Result::Err { error: failure } => { return 1; }
                }
            }
            Result::Err { error: refused } => { drop buffer; return 0; }
        }
    }
}"#;
    assert!(
        compile(leak_error_payload)
            .unwrap_err()
            .iter()
            .any(|(c, _)| c == "Q600")
    );
    let ref_leak = refused(leak_error_payload);
    assert!(matches!(
        ref_leak.refusal,
        LivenessRefusal::UndestroyedGeneration(1)
    ));
}

#[test]
fn pure_and_fallible_scalar_computations_are_checked_on_every_path() {
    // Pure Compute + fallible TryCompute in both entry and worker.
    let source = r#"#import std.concurrency;
concurrency checked;
fn compute_worker(b: own<Buffer<i32>> use one, d: i32) -> own<Buffer<i32>> effects { throws<ArithmeticError> } {
    let v = qcore_buffer_read(b);
    let doubled = v + v;
    let q = doubled / d;
    let u = qcore_buffer_write(b, q);
    return move b;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<ArithmeticError>, spawn, join, may_block } {
    let seed: i32 = 10;
    let b = qcore_buffer_new(seed)?;
    let denom: i32 = 2;
    let checked_sum = seed + denom;
    let w = qcore_buffer_write(b, checked_sum);
    thread scope s {
        match spawn s compute_worker(move b, copy denom) {
            Result::Ok { value: h } => {
                match join move h {
                    Result::Ok { value: b_back } => {
                        let out = qcore_buffer_read(b_back);
                        drop b_back;
                        return out;
                    }
                    Result::Err { error: arith } => {
                        return 1;
                    }
                }
            }
            Result::Err { error: refused } => {
                drop b;
                return 2;
            }
        }
    }
}"#;
    // Notice: if `compute_worker` faults at `doubled / d`, `b` is NOT dropped!
    // Both the task checker AND the liveness obligation must refuse it!
    assert!(
        compile(source)
            .unwrap_err()
            .iter()
            .any(|(c, _)| c == "Q600")
    );
    let ref_arith_leak = refused(source);
    assert!(matches!(
        ref_arith_leak.refusal,
        LivenessRefusal::UndestroyedGeneration(1)
    ));

    // Clean version: worker only borrows the Buffer (read-only), so an
    // arithmetic fault leaves custody with the creator, who drops it on both
    // the Ok and Err join arms.
    let clean = r#"#import std.concurrency;
concurrency checked;
fn compute_reader(b: borrow<Buffer<i32>>, d: i32) -> i32 effects { throws<ArithmeticError> } {
    let v = qcore_buffer_read(b);
    let q = v / d;
    let ok = q > 0;
    let wide = q as i64;
    return q;
}
fn main() -> i32 effects { alloc, throws<AllocError>, throws<ArithmeticError>, spawn, join, may_block } {
    let seed: i32 = 10;
    let b = qcore_buffer_new(seed)?;
    let denom: i32 = 2;
    let total = seed + denom;
    let w = qcore_buffer_write(b, total);
    thread scope s {
        match spawn s compute_reader(read b share 512, copy denom) {
            Result::Ok { value: h } => {
                match join move h {
                    Result::Ok { value: q } => {
                        drop b;
                        return q;
                    }
                    Result::Err { error: arith } => {
                        drop b;
                        return 1;
                    }
                }
            }
            Result::Err { error: refused } => {
                drop b;
                return 2;
            }
        }
    }
}"#;
    let module = compile(clean).unwrap();
    let ev = evidence(&module);
    // Worker has 2 TryCompute outcomes (Ok and Err) -> both walked and checked!
    assert!(
        ev.paths()
            .iter()
            .any(|p| p.path.choices.contains(&PathChoice::WorkerCompute {
                task: 1,
                succeeded: true,
            }))
    );
    assert!(
        ev.paths()
            .iter()
            .any(|p| p.path.choices.contains(&PathChoice::WorkerCompute {
                task: 1,
                succeeded: false,
            }))
    );
    for checked in ev.paths() {
        assert_eq!(
            check_facts(&checked.path.facts).unwrap(),
            checked.certificate
        );
    }
}
