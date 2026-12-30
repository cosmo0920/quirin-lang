# Concurrency rules

Current rule text, routed by the [rule router](README.md), which says what to
read. Rule numbers and anchors are stable; backticked paths are repository-relative.

<!-- generated:rules:start — edit docs/agents/rules/<id>.md, then run python3 scripts/gen_rule_docs.py -->

<a id="constraint-15n"></a>

<!-- preserved:constraint-15n:start -->
15n. **The F02 trace boundary refuses a range write lease, and refusing is the
    measured answer — do not turn it into a drop.** `reference_trace` crosses
    from the reference run's observation alphabet
    (`qcore_core::task_execution::TaskEvent`) into the F02 observable alphabet
    (`ObservedEvent`). Card `CT03-PROOF-ALPHABET` grew the observable side by
    the T05 Buffer write and proved that conservative; card `WRITE-LEND-TASKS`
    added two range-write-lease constructors to the observation side, and they
    stay **outside** the observable alphabet. `TRACE-ALPHABET-LEASE-BOUNDARY`
    (wave 32) discharged the residual that recorded the arm as an unproven,
    unexercised integration-time resolution. Three facts must survive
    refactors. **First, the arm is reachable today** — card
    `WRITE-LEND-TASKS`' own admitted flagship produces a reference run whose
    third event is a `BufferLeased`, so this is a live path and not a
    defensive one; `compiler/tests/trace_alphabet_lease_boundary.rs` drives it,
    and **three of its five tests** were shown non-vacuous by mutating the arm —
    not five, as this constraint claimed until wave 34
    (`LEASE-BOUNDARY-MUTATION-COUNT-OVERSTATED`; the card's own report published
    the three counts honestly and the ledger's paraphrase inflated them). The
    measurement, re-derived against `crates/qcore-core/src/task_trace_relation.rs`:
    silent-drop 3/5, admitting mis-encode 3/5, wrong index 2/5, union of
    arm-sensitive tests **3**. The other two exercise **neighbouring routes by
    construction** and no arm mutation could falsify them:
    `dropping_the_lease_events_would_have_produced_an_admitted_order` builds the
    dropped encoding itself and calls `reference_trace` on an already-lease-free
    observation, and `the_rendered_lease_lines_are_outside_the_parsers_alphabet_too`
    exercises `parse_observed_trace`. The discharge claim itself is **not**
    weakened by this correction: the arm is genuinely driven.
    **Second, dropping is an *admitting* mistake, not a lossy one**: the
    flagship's lease-free remainder is a trace `AdmittedCausalOrder::declare`
    **accepts**, as a causal order for a run in which two workers held
    outstanding write authority the order never mentions — measured, and proved
    as `QCore.TaskTraceLeaseBoundary.the_dropped_encoding_would_have_been_admitted`.
    A `filter` in place of the `return Err` therefore moves in the direction
    invariant 1 forbids. **Third, the index a refusal carries is the offending
    event's own position and the first such** — proved
    (`refusal_points_at_a_refused_event`, `refusal_is_the_first`), so the Rust
    pin `index: 2` is an instance rather than a coincidence; and on success the
    encoding is positionwise, which is the formal content of "never silently
    dropped" (`encoding_is_positionwise`, `encoding_preserves_length`). The two
    other construction routes into `AdmittedCausalOrder` cannot carry a lease
    at all: `parse_observed_trace` has no tag for the rendered lease lines, and
    `declare` takes `Vec<ObservedEvent>`, which has no lease constructor. **Amended, card
    `WRITE-LEND-TASKS-EXERCISE` (wave 36), which DECIDES the forward question
    `TRACE-ALPHABET-LEASE-GROWTH-UNDECIDED` rather than leaving it open.** That
    residual asked whether the observable alphabet should grow to carry leases
    once a worker exercised its authority. A worker now does, and **the answer
    is no — the alphabet does not grow**, on a ground the exercise itself
    supplies rather than on the absence of one: `AdmittedCausalOrder` is a
    **sequence**, so admitting a run means stating one causal order over its
    events, and two workers holding disjoint write leases write their bytes
    with no causal edge between them and no synchronization until their joins.
    Any order the alphabet could carry would **assert an ordering the run does
    not have** — which is the situation constraint 15a answers with a
    window-and-emitter relation, and is the opposite of F02's premise. The two
    byte events therefore join the lease events on the **refusing** side, so
    the alphabet did not grow and no existing digest moved. Reachability is
    deliberately *not* the ground, and that is measured: in a real exercised
    program the lease event always precedes the byte write, so growing the
    alphabet by the byte events alone would have decided nothing — both facts
    are driven, the refusal on a synthetic observation carrying no lease event
    so the arm is exercised rather than shadowed, and the shadowing itself on a
    compiled program. The operative consequence is unchanged and is now a
    decision rather than a pending question: write-lend programs sit outside
    F02 relational comparison **by construction**, their native evidence being
    sanitizer, allocation-count and the byte-identical stdout of a strict
    comparison whose windows are the joins. Re-opening this needs CT03's
    method — a conservativity theorem plus a rule shown non-vacuous in both
    directions — **and** a causal-order semantics for concurrent byte writes,
    which is the half the sequence shape denies. **Appended, card
    `CT07-TWO-THREAD-PROOF-LEG` (wave 39; it amends nothing above).** The
    refusal is now also what a proof leg rests on: CT07's `proof` stage is
    bound **through the scoped-task ledger's lease set** —
    `QCore.Ct07LeaseLedger.replay_reaches` turns the reference execution's
    lease opens and closes into a `Reachable` witness for wave 31's
    `no_byte_has_two_write_authorities` — precisely because the trace route is
    closed, and the leg's last assertion **pins** that closure
    (`AdmittedCausalOrder::derive` refuses CT07's own observation;
    `CT07-PROOF-LEG-F02-PREMISE-PIN`). A card that re-opens this boundary by
    CT03's method therefore removes that one assertion **deliberately in the
    same change**, states whether CT07's proof stage stays on the ledger
    binding or is additionally derived through the trace, and records the
    choice here — the leg must not be left to go red as a side effect, and
    the ledger binding must not be dropped on the ground that a trace route
    now exists: the two bind different hypotheses (a state the ledger admits;
    an order the alphabet admits), and neither implies the other.
    `trace-alphabet-lease-boundary`, `ct03-proof-alphabet`, `write-lend-tasks`,
    `write-lend-tasks-exercise`, `ct07-two-thread-proof-leg`.
    **Appended, card `CONF-LIFETIME-SOURCE-LOWERING` (it amends nothing
    above).** `qcore_core::generation_liveness::facts_of_trace` is a second
    crossing out of the observable alphabet, into the facts `check_concurrent`
    decides, and the same rule holds there: an event that touches a generation
    in a way the facts cannot say (a write, a worker's allocation, a Buffer
    result, a failed join) refuses the whole trace. A generation is the
    identity and an address never is. The emitted read log takes the
    generation from memory, so after address reuse a stale handle is logged
    under its successor's generation and the facts alone pass; keep the
    comparison with the module's checked paths (`LivenessEvidence::path_of`)
    beside the check. A slot stays bound after its drop on purpose, so that a
    stale use reaches the checker. `conf-lifetime-source-lowering`.
    **Appended, card `CONF-LIFETIME-SOURCE-SHAPES`: the root's write is now
    a fact.** It replaces "a write" in the refusing list above with "a write by
    a task other than the root". The checker's shares are fixed for a program,
    so the lowering cuts a generation into authority phases, each its own
    checker resource, and ends a lent phase with `Destroy` before the write.
    Accesses in different phases are never compared by the checker. Two things
    therefore carry the soundness and must stay together: that `Destroy`, and
    the refusal of a borrower created before the payload was last set
    (`check_windows`). `destroyed_resources` in such a certificate lists
    phases; read it through `authority_phases`. `conf-lifetime-source-shapes`.
    **Appended, the same card's second slice: a Buffer moved into a worker is
    now three facts** (`Move`, a write with its task, `MoveBack`). They replace
    "a write by a task other than the root" and "a Buffer result" in the
    refusing list above; a worker's allocation, a Buffer result of the root, an
    error that carries a Buffer and a failed join still refuse the whole trace.
    `check_concurrent` ties no access to custody, so a moved generation gets a
    phase whose only holder is its worker, handed over with `TransferCustody`.
    Never pass `synchronized: true` as a constant: a move is an edge only
    inside its worker's creation, a return only when the join is the next fact.
    The log has no line for a move, so `facts_of_trace` derives it from what
    only an owner does, a release or a returned Buffer, and a loan of the same
    generation to that child denies it. A child that only reads or writes what
    it was given counts as unauthorized. Keep the path comparison: the
    derivation says what the run did, not what the source meant. The proof that
    ties the phases to the model covers lists without these facts
    (`LivenessMonitor.Plain`); for them the decision vectors do.
    `conf-lifetime-moved-buffers`.
    **Appended, the same card's third slice: a worker's allocation is a fact**
    (`Create` with its task). It replaces "a worker's allocation" in the
    refusing list above. The generation's first phase is the worker's alone, so
    the root has nothing until the return and the join. The creation is lowered
    as the worker's write: that is what makes the checker refuse one by a task
    that is not running. The identity (`task * 2^32 + n`) is too wide for the
    checker, so the phase gets a fresh number; never truncate it. No soundness
    rests on the numbering, only on custody, because a run may show the root
    guessing one. What a child created was not moved into it, so `moved_into`
    leaves it out. A worker with an allocation raises when it fails, so the
    source lowering walks each path of the worker and takes the join outcome's
    edge from it. The log does not name who created a task, so never read a
    nested run by these facts alone. The proofs over the phases still ask for
    `Plain`, which excludes this fact too. `conf-lifetime-worker-allocations`.
    **Amended, card `CONF-LIFETIME-NATIVE-HANDLE-IDENTITY`: the sentence on
    the emitted read log no longer holds for a module that carries liveness
    evidence.** Its task values carry the generation the handle was given
    beside the pointer, every Buffer event names that one, and a second event
    names the object's own generation if it is another
    (`task_c_emit::handle_runtime`, `QCore.NativeHandleIdentity`). A stale
    handle after address reuse is then refused by the facts alone. Keep both
    events: the handle's catches the stale use, the object's a misdirected
    pointer. Keep the path comparison too: a value copied whole from the wrong
    live slot agrees with its object. A module without the evidence keeps the
    plain runtime, whose bytes the two F02 digests pinned until their programs came to
    carry the evidence.
    `conf-lifetime-native-handle-identity`.
    **Appended, card `CONF-NESTED-WORKERS-STACK-CELLS` (it amends nothing
    above).** A stack cell has no generation, so no event of either run names
    its loan or move, and the event-level refusal cannot see it.
    `AdmittedCausalOrder::derive` therefore also reads the run's task table
    and refuses (`UnallocatedUse`) a run that hands a child a resource the
    trace never allocates
    (`QCore.TaskTraceLeaseBoundary.an_unshown_crossing_is_refused`). Without
    it the remaining events are an admitted order that omits the crossing.
    `conf-nested-workers-stack-cells`.
<!-- preserved:constraint-15n:end -->

<a id="constraint-15o"></a>

<!-- preserved:constraint-15o:start -->
15o. **(card `MUTEX-SHARE-CROSS`.)** A `protected N` payload crosses a task
    boundary only through `thread scope NAME share PLACE under MUTEX { … }` on
    `source.mutex.guard.v1`, and the decision is in **three** halves that must
    not be merged: classification is `qcore_core::transfer`'s (the fifth row;
    each sharing mode requests **one** protocol and is admitted exactly when
    the kind's discipline is that protocol — do not restore the arm that took
    whatever protocol the kind named); the **absent** and **mismatched**
    protocol gates are the crossing's, because the judgment cannot see a
    generation's declared footprint; and **unverified** is the *unedited*
    `CheckedMutexInvariantV1` checker's own `Q611`. Do not re-implement a
    guard rule beside the judgment. The clause is **opt-in**: a child without
    it lowers byte-identically, and the load-bearing reach rule
    (`Frame::admits_reach`) applies only to a declaring child and only in the
    refusing direction. `MUTEX_SHARING_GAP` stays `false` — the *task* route's Buffer still has
    no mutex. A checked mutex trace is rendered when the backend has a
    rendering for its task structure and published without C when it does
    not. Since card `MUTEX-SHARE-CROSS-EMISSION` (wave 36) there are **two**
    rendered shapes, decided by `mutex_c_emit::classify_trace`: the single-
    task trace, byte for byte what it always emitted, and a **non-nested
    fork/join** trace whose children's events are *contiguous* between their
    `Spawn` and `Join` — which is what the declared crossing lowers to —
    rendered with real `thrd_t` children over the existing `mtx_t` emission,
    the generations and protected allocations moved to file scope so a
    child's own function can name them. Everything else stays outside and is
    published **without** C, never with C the backend did not produce: a
    guard-local join, a nested spawn, a child's events interleaved with its
    parent's, a custody transfer, a registered waiter, and a typed-error
    exit inside a child, whose exit status the model gives no meaning at the
    join. Three things must survive refactors. The **contiguity** premise is
    what makes "create the thread, then block in `thrd_join`" a realisation
    of the *checked* order rather than one interleaving of it — do not widen
    the admitted shape without re-deriving it. The **creator performs no
    trace event while its child runs**, proved as `QCore.MutexShareCrossEmis
    sion.the_creator_performs_no_event_while_its_child_runs`, so this
    backend witnesses a real thread boundary and **nothing about contention,
    a data race or the C memory model**; no such claim may be made from it
    (`MUTEX-SHARE-CROSS-EMISSION-NO-CONTENTION`). **The ThreadSanitizer rows
    that exist since waves 37 and 39 do not change that, and measuring why
    sharpens it**: `TSAN-ROWS-2` runs CT46's own case as a subject and it is
    clean, but that case is **serial by construction**, so the forcing header
    attaches to nothing, no worker is released and the clean row witnesses
    nothing about contention — which is the theorem above, observed. A clean
    detector is in any event evidence about the schedules realised, never a
    proof of race freedom, and the rows are Linux only
    (`docs/reports/{task-route-tsan,tsan-rows-2}/README.md`). And the
    **operation/log adjacency** is
    load-bearing evidence, not formatting: the native comparison compares
    the *logged* sequence, so deleting a real `mtx_lock` while keeping its
    log line was measured byte-identical and clean under the sanitizers —
    one renderer writes both, adjacently, and `run_mutex_crossing` asserts
    that on the emitted text (`MUTEX-SHARE-CROSS-EMISSION-LOGGED-SEQUENCE`).
    `mutex-share-cross`, `mutex-share-cross-emission`.
    **Landed at the wave-35 close, three waves after the card proposed it**
    (`MUTEX-SHARE-CROSS-INTEGRATOR-LIST-UNLANDED`, the measured cost of
    `WAVE-32-CLOSE-UNSWEPT`): the words above are the card's §13.1 block quote
    reproduced by card `SWEEP-BLIND-SPOTS` §6.1 and landed unchanged. The
    number `15o` is the integrator's, the card having left it unassigned.
    Wave 35's `MUTEX-SHARE-CROSS-ARMS` supersedes one sentence of that card's
    report from its own record (constraint 21, not by editing it): the four
    arms of these rules that no test drove are now **two driven** by
    `crates/qcore-frontend/tests/mutex_share_cross_arms.rs` and **two proved
    unreachable** and kept as backstops justified by
    `QCore.MutexShareCrossArms` — and the two dead arms are **not** dead for
    the same reason, arm C's admitting protocol being a literal (so its residue
    is empty for *every* kind, independent of the only-pair property) while
    arm D does rest on that property. `mutex-share-cross`,
    `mutex-share-cross-arms`, `sweep-blind-spots`.
    **Appended, card CONF-10 (it amends nothing above).** The task route's
    `own<Buffer>` now has a mutex **at the model level**:
    `qcore_core::task_mutex_share` hands one composed trace to the unedited
    `ScopedTaskLedger` and the unedited mutex checker, and decides by four
    refusing composition rules what neither sees — the share gate (live
    generation, over this Buffer, creator holds custody), the reach gate (a
    non-custodian reaches only through a share its own creation declared),
    the release gate (no drop of the Buffer and no destruction of its
    generation while a share is outstanding, spawn..join) and activity and
    completion. Two of them are measured load-bearing: each refuses a trace
    the mutex checker alone admits. Do not move the custodian's reach out of
    the ledger, and do not let the release gate defer to the mutex checker's
    happens-before order: the gate pins custody for **every** interleaving,
    where the checker sees one (`QCore.TaskMutexShare.theLenderKeepsCustodyWhileShared`).
    `MUTEX_SHARING_GAP` still reads `false` and the judgment still refuses
    `(OwnedBuffer, ShareUnderMutex)`: no source text reaches the composition
    (`MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`). `conf-10-mutex-share-cross-task-buffer`.
    **Appended, card CONF-12 (it amends nothing above).** Source text now
    reaches the composition: `qcore_frontend::source_task_mutex` lowers
    `let m = mutex guards b;`, `with lock` in the creator and in
    `shared<Buffer>` workers, and the capture `share b under m` so that every
    CFG path — the success path and each allocation and spawn failure edge,
    each under two child placements — is one trace checked by
    `check_task_mutex_share`, and the module is admitted only when all are.
    The judgment admits `(OwnedBuffer, ShareUnderMutex)` through a third class
    direction, `mediated_under`, which the mutex mode alone reads; read
    sharing and write leasing keep their protocols, and
    `MUTEX_SHARING_GAP.requestable` is `true`. A failure edge joins every
    outstanding child **before** it destroys a generation or drops a Buffer;
    keep that order — releasing first is rule 3's refusal
    (`QCore.TaskMutexShareSource.theFailureCleanupPassesTheReleaseGate`).
    Arm D of `lower_declared_share` is now dead by the kinds that lowering
    feeds, not by uniqueness of the admitting kind
    (`QCore.MutexShareCrossArms.theLookupAlwaysHits` over `fedKinds`). The
    lowering is check-only and `compile_files` does not select it
    (`MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`).
    `conf-12-mutex-share-cross-task-buffer-source`.
    **Appended, card MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE (it amends nothing
    above).** `compile_files` now selects that lowering, on
    `source.task-mutex.v1`, one row ahead of `source.mutex.guard.v1` and only
    when `selects_task_mutex_route` holds: `has_source_task_mutex` and some
    function lowers in the grammar. Keep the second half: without it a module
    outside the grammar would lose the mutex route's refusal
    (`QCore.RouteSelection.outside_the_task_mutex_shape_nothing_moves`,
    `the_task_mutex_row_takes_only_from_the_mutex_row`). Every path's
    certificate is rechecked by `recheck_task_mutex_share_certificate`, which
    has its own kernel, both before publication and inside the emitter.
    `qcore_core::task_mutex_c_emit` renders the paths whose children run
    directly after their spawns: a child's segment stays contiguous, a failure
    path is the normal trace's prefix followed by the creator's release, and
    anything else is refused. The emitted turn protocol makes the program
    realise that one order, so its native, sanitized and ThreadSanitizer runs
    are **no** evidence about contention
    (`MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION`). The control flow is
    modelled by `QCore.TaskMutexEmission.everyExecutionIsACheckedTrace`; it is
    not a refinement theorem about C.
    `mutex-share-cross-task-buffer-route`.
    **Appended, card MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION (it
    amends nothing above).** `task_mutex_interleaving` renders the same paths
    without the turn protocol, beside the serial program and never instead of
    it. A published certificate covers one order, so
    `emit_task_mutex_concurrent_c11` first enumerates **every** interleaving of
    every path and hands each to `check_task_mutex_share`; it refuses on one
    refusal, on a point where no task can continue, and past
    `MAX_INTERLEAVINGS`. Do not call `emit_without_turns` from anywhere else,
    do not sample instead of enumerating, and do not widen `Sync::enabled`
    without `QCore.TaskMutexInterleaving`
    (`everyInterleavingIsExplored`, `everyInterleavingIsAdmitted`). Its unlock
    is logged **before** it is performed, unlike every serial backend's: logged
    after, another task's lock line could come first and the log would not be
    the order that ran. Each native run is replayed to the interleaving it
    logged, and the Linux rows make one task hold the generation until another
    has failed to take it, so contention is observed and not assumed. The
    enumeration is about event orders; a run is one schedule on one host;
    neither is a theorem about the C text.
    `mutex-share-cross-task-buffer-concurrent-emission`.
    **Appended, card TASK-MUTEX-CONCURRENT-EMISSION-REACH (it amends the
    coverage sentence of the paragraph above and nothing else).** The
    concurrent program now has two grounds, published per path as `Ground`.
    `task_mutex_discipline::check_discipline` reads one path and enumerates
    nothing; `QCore.TaskMutexAdmission.everyOrderOfADisciplinedPathIsAdmitted`
    proves that what it admits is admitted in every interleaving, at any size.
    A path it refuses still needs the whole enumeration. Keep the enumeration
    running on every disciplined path that fits `MAX_INTERLEAVINGS`: it shares
    no code with the gate, and it overrules it. Do not replace the gate with
    "one order was admitted": that is false when a child locks a generation its
    creation did not declare
    (`QCore.TaskMutexAdmission.oneAdmittedOrderIsNotEnough`). A premise
    dropped from `check_discipline` must be dropped from
    `QCore.TaskMutexDiscipline.disciplined` first and the theorem proved again;
    the rows of `task_mutex_discipline.vectors.json` bind the two, and are a
    sample. The option `CompiledModule::with_concurrent_tasks`
    (`quirin --concurrent-tasks`) works on the compiled module, so the default
    output cannot move; it accepts the discipline only, and it returns a
    refusal and never the serial program.
    `task-mutex-concurrent-emission-reach`.
    **Appended, card MUTEX-RAISE-CONTINUES-THE-TRACE (it amends nothing
    above).** On `source.mutex.guard.v1` a `raise` ends the task that performs
    it, and `lower_statement` refuses (`Q600`) every later statement of that
    task, in an enclosing section or in its own body. Keep the test keyed by
    task and at that one entry point: a child's raise does not end its parent,
    and a per-section test would miss the enclosing bodies. Emitted cleanup is
    not a statement; do not route it through that test. The Lean counterpart
    is in `QCore.SourceMutexTrace` (`error_exit_is_followed_by_cleanup_only`,
    `enclosing_statement_after_an_inner_raise_is_refused`), for flat sections
    and for ranked nested ones.
    `mutex-raise-continues-the-trace`, `mutex-source-trace-nested-forms`.
    **Appended, card MUTEX-SOURCE-TRACE-REMAINING-FORMS (it amends "applies
    only to a declaring child" above).** `lower_child_task` gives a child the
    declaration of its creator when it states none, so the reach rule holds
    for every task below a declaring child and not for that child alone. Do
    not build a child frame from the child's own header only: one plain block
    then lifts the rule, and the core cannot see it, because the access is
    correctly locked. The Lean counterpart is `Crossing.reach` with
    `a_declared_crossing_bounds_its_subtree`; the control is
    `a_child_of_a_declaring_child_reaches_the_declared_payload_only`. The
    checker model's guard keeps the interval of each fact
    (`GuardRecord.facts`), as the Rust checker does: keep the two precise
    together, since a model that ends every fact at a write or a growth
    disagrees with the route on programs that use a fact about another
    payload of the same mutex.
    `mutex-source-trace-remaining-forms`.
<!-- preserved:constraint-15o:end -->

<a id="constraint-27"></a>

<!-- preserved:constraint-27:start -->
27. The mutex model supports initially-unlocked non-recursive mutexes only.
    Dynamic shapes, condition variables, try/timed locks, rwlocks and recursive
    acquisition are represented refusals, not omissions. `remaining-t02`.
    **Amended, card `W47-CONDVAR-JOIN-PUBLICATION` (wave 47; user decision
    of 2026-09-28: lift only what the in_tail track needs).** Three condition
    variable shapes are lifted, and only on the census route of gateway rule
    10q, which derives them; nothing else about the mutex model changes. (1)
    `pthread_cond_wait` and `pthread_cond_timedwait` inside a `while`/`for`
    loop that rechecks a predicate, where the predicate and the guarded
    results are read under the same mutex the wait releases and reacquires; a
    timed wait's nonzero return leaves the loop with no result claim. (2)
    `pthread_cond_signal` while the waiter's mutex is held. (3)
    `pthread_cond_init`/`pthread_cond_destroy` only in a quiescent phase:
    before publication, after the last signal is ordered by the mutex (a
    derived single-signal premise), or after a checked join of every live
    thread. **These stay refused:** `pthread_cond_broadcast`; a wait outside a
    predicate loop; a signal without the mutex; one condvar used with two
    mutexes; statically initialised condvars; C11 `cnd_*` waits (the libc
    custody declarations are unchanged); rwlocks; try/timed mutex locks;
    recursive and dynamic mutex shapes. The lift is not a mutual-exclusion,
    deadlock or liveness claim, and the per-unit resource route still refuses
    every declared condvar call. `QCore.CondvarJoin`;
    [report](../reports/archive/waves-40-47/w47-condvar-join-publication/README.md).
    **Appended, card CONF-13 (it amends nothing above).** On the checked
    mutex route every `UnsupportedSynchronization` kind stays refused at
    `Q622`, each with the ground spec §L16.2 states and
    `qcore_core::mutex_sync_kinds::refusal_ground` returns (bound to
    `QCore.MutexSyncKinds.refusalGround` by decision vectors). The load-bearing
    model fact is that a `Lock` of a held generation is refused, never parked:
    the model has no blocking state, so it cannot read a condition-variable
    wait, a recursive or shared acquisition, or a deadlock — deadlock freedom
    is out of scope, not proved, with or without ranks. `source.mutex.guard.v1`
    lowers its refusal forms through one table
    (`mutex_sync_kinds::SourceRefusalForm`): the unranked nested section and
    the new `wait MUTEX with GUARD;` (a condition-variable wait). C11/POSIX
    primitive spellings are not forms: they refuse at `Q013`, and constraint
    14's census rejects reserving them (the libc contract corpus declares
    them). Do not admit a kind without its own source form, checker rule,
    Lean theorem and sanitized native run.
    [report](../reports/conf-13-conf-mutex-sync-kinds/README.md).
    **Amended, card `LIBC-PTHREAD-TRYLOCK-CUSTODY` (contract specification
    C04.10).** `pthread_mutex_trylock` is admitted as a **custody-only**
    declaration in `quirin-provider-libc` (`libc/pthread_mutex.qv`:
    `resource_borrowed(mutex)`, `resource_return_none()`, `revision flexible`),
    carrying no lock-state, mutual-exclusion, or synchronization claim. Nothing
    about the mutex model or the rule 10q census changes: try/timed mutex locks
    remain refused (`Q622` on the checked mutex route;
    `ReadRefusal::TryOrTimedLock` in the condvar census), and
    `pthread_mutex_timedlock` stays undeclared.
<!-- preserved:constraint-27:end -->

<!-- generated:rules:end -->

## Field-footprint profile boundary — CT10

`source.bitfield-concurrency.v1` derives one
declared record layout and actual `write OBJECT.FIELD` spawn captures into
`DisjointFootprintsV1`. Its certificate proves only field-footprint
independence on the explicit `SpawnAndJoinSucceed` premise; it runs no
scoped-task ledger, emits no C and publishes no reference/native execution.
Adjacent bit-fields in one declared storage unit refuse at `Q661`; ordinary
disjoint fields and distinct bit-field units are admitted controls. Declared
target layout and Rust-to-Lean correspondence remain premises.

It must not be exported as a checked scoped-task certificate. Ordinary
record/task refusals are unchanged outside this explicit-layout profile.
[Scope and controls](../reports/ct10-source-layout/README.md).
