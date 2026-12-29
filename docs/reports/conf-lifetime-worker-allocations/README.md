# CONF-LIFETIME-SOURCE-SHAPES: Buffers a worker creates

Requirement row R01. Base `7745d77e0`. Third slice of the card, after
[payload writes by the creator](../conf-lifetime-source-shapes/README.md) and
[moved Buffers](../conf-lifetime-moved-buffers/README.md).

**Increment.** A scoped-task module whose workers create `i32` Buffers of their
own now reaches `check_concurrent` on every path. The worker may read, write,
destroy or return what it created. Before, one such worker gave up the whole
claim. `full_conformance` stays false.

## Why the claim is sound

The question left by the second slice was whether a worker's generation can have
an identity the creator cannot hold before the join.

- **Identity.** The reference run and the emitted runtime number a Buffer
  `task * 2^32 + n`, with `n` counted by the task itself. The lowering uses the
  same number. Two workers that allocate at the same time therefore get
  different identities under every schedule, and the source has no name for a
  worker's Buffer until the joined result binds one.
- **Authority, not secrecy, carries the proof.** A broken program may still hold
  the identity early, so nothing rests on the numbering. The generation's first
  phase has the worker as only holder and first custodian. Any use by the
  creator before the return and the join is an access without a share or a
  destruction by the wrong custodian. A use listed before the creation is a use
  of a generation that does not exist.
- **The creation is the worker's write.** The checker has no creation event. As
  a write, it is taken only from a task that is running, so a creation by a task
  that never started or was joined is refused by the checker itself.
- **The wide number is never truncated.** The checker names resources with 32
  bits. The phase of a worker's generation gets a fresh number above every
  generation of the root's; a root generation that wide is refused as before.

`check_concurrent` is unedited.

## Paths

An allocation can fail, and a worker has to raise then. So the worker has one
path for each outcome, and the lowering walks them all, as it does the
creator's. On each, the creator takes the join's success or error edge that the
worker's end decides. A guess would have added paths no run takes.

## The admitted shape

The earlier slices' shape, plus workers whose blocks form no cycle and that
allocate `i32` Buffers, bind scalars, read, write and drop what they hold, and
end by returning a scalar or an owned Buffer or by raising an error that carries
nothing. An allocation counts as `i32` when its initial value is an `i32`
literal, parameter, copy or read result.

`NotClaimed` as before: a typed payload, an error that carries a Buffer, a
worker with a computation, records, a range write lease, a nested worker, and
std-io composed around such forms.

## The observation

The log already names the task of an allocation. `facts_of_trace` reads it as a
creation by that task, and a Buffer the child created itself is not read as
moved into it. The log does not say who created a task, so a nested run is read
as if the root had created all its tasks. That was so before; it is now written
at the function, with the rule to compare with the checked paths as well.

## What moves

No verdict: of the 518 tracked `.qr` programs of this tree, compiled with the
base's liveness module and with this one, none changed between accepted and
refused. No printed byte.

**Emitted C moves** for 13 programs that existed, because a module with the claim
names every Buffer use by its handle: `CT16/case.qr`, `CT37/case.qr`, four of
`CT22` (`both_models`, `case`, `no_region`, `spent_out`), four of `CT23`
(`no_arm`, `partial`, `restored`, `spent`) and three of `epoch_credit/CT25`
(`case`, `dropped_owner`, `sequenced_owners`). The last eleven are composed with
an epoch plan and carry the claim on their task module. No pinned digest moves.

| Pin | Before | After |
|---|---|---|
| Tracked sources in `qr_lexical_selector_census.rs` | 171 | 172 |

## Evidence, by kind

| Evidence | What it shows |
|---|---|
| Source route | All seven paths of `allocate.qr` carry a certificate: each creation and each allocation that fails, and the success path, on which the first worker's Buffer comes back, is read, lent and destroyed, a third worker destroys its own, and the creator makes one last. CT16 has five paths. |
| Native run | The unmodified emission under ASan, UBSan and (on Linux) LSan, with the generations of three tasks at one address, is the checked path, and the F02 relation, which compares payloads, holds. Each of the three failing allocations takes another checked path. Two workers that allocate while both run give the checked identities. |
| ThreadSanitizer (Linux) | Both programs are clean unforced and under both forced schedules. |
| Lean model | `QCore.GenerationLiveness`, bound to Rust by 124 decision vectors (27 new). |
| Differential run | 600,000 generated fact lists, three seeds, decided alike by the Rust check and the Lean `decideFacts`; 218,625 were admitted with a worker's creation. Run once. |
| CT mapping | none added |

## Negative controls

| Control | Task checker (unchanged) | Liveness check on the same source |
|---|---|---|
| Worker keeps its own Buffer | `Q600` | `UndestroyedGeneration` |
| Worker reads it after destroying it | `Q600` | `DeadResource` |
| Creator reads what came back after destroying it | `Q600` | `DeadResource` |
| Creator destroys what came back while it is lent | `Q600` | `NonquiescentDestruction` |
| Creator never destroys what came back | `Q600` | `UndestroyedGeneration` |

Mutated emissions, refused by the observed facts:

- The worker publishes its pointer and the creator reads or writes through it
  before the join. AddressSanitizer is silent, since the object is alive. The
  log prints a worker's events at its join, so the use has no creation before
  it; put in the order they happened, it is an `UnauthorizedAccess`.
  ThreadSanitizer reports the read.
- The creator reads a Buffer its worker has destroyed (also reported by ASan).
- A worker makes a second Buffer and returns that one; the first is named as
  undestroyed.

## Lean

New in `proof/QCore/GenerationLiveness.lean`, for every fact list:

- `creator_use_of_a_workers_generation_waits_for_the_return`: whatever the root
  does with a generation a worker created comes after that worker's return and
  its join. It assumes nothing about how identities are chosen.
- `an_identity_has_one_creator`: no two facts start one identity, whichever
  tasks they belong to.
- `admitted_worker_generations_are_destroyed`.
- `every_access_is_ordered_with_every_write` and
  `lend_after_write_is_to_a_later_task` now count a creation, by the root or by
  a worker, as a write.

`admitted_read_was_given` and `worker_write_needs_custody` name the third way to
hold a generation, having created it. Their old statements were about lists that
could not contain one.

The monitor and phase equivalences still ask for a `Plain` list, which now
excludes a worker's creation too; they cover exactly what they covered. For the
new fact the Rust phases are tied to the model by the vectors and the
differential run, not by a proof. These are statements about the model, not
refinement theorems.

## Mutations

[`scripts/mutate_worker_allocations.py`](scripts/mutate_worker_allocations.py)
changes one check at a time and requires a test to fail. It also runs the
second slice's 38 mutations at their present anchors. All 56 are caught. The log is
[`mutations.txt`](mutations.txt).

## Proposed text for row R01

For the integrator; the row is not edited here.

- `support.source.note`: "one shape: scoped-task modules whose creator and leaf
  workers allocate `i32` Buffers; the creator reads and writes its own, lends
  them to read-only leaf workers, moves them into leaf workers that read, write,
  destroy or return them, takes back what a worker created, joins and drops
  them; every path, failed allocations included, is lowered onto
  check_concurrent."
- `remaining_boundary`, replacing "Still open: worker allocations, typed
  payloads, nested workers and leases make no liveness claim
  (CONF-LIFETIME-SOURCE-SHAPES); for that shape without moved Buffers," with "A
  Buffer a leaf worker creates is in that shape too: the creator has no
  authority over it before the worker returned it and was joined. Still open:
  typed payloads, errors that carry a Buffer, nested workers and leases make no
  liveness claim (CONF-LIFETIME-SOURCE-SHAPES); for that shape without moved
  Buffers and worker allocations,".

## Follow-ups

`CONF-LIFETIME-SOURCE-SHAPES`, `LIVENESS-SOURCE-TRACE-WIDER-SHAPES` and
`LIVENESS-PHASES-CUSTODY-PROOF` are amended. None is retired or added.

## Files likely to conflict

`compiler/tests/qr_lexical_selector_census.rs` (the merged count is the sum of
the additions), spec §L16.2, `docs/agents/rules/15n.md`, and the generated
`docs/agents/concurrency.md` and `docs/reports/INDEX.md`.

## Gate

Scoped gate `scripts/gate_scope.py --base 7745d77e0` at `89e2f5575`, through
`private/toolchain/env.sh`; logs in the card worktree's `private/gate/`. **Gate
exit 1**, for one Python test. Only records changed after it.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean (scoped) | 0 | 4 audits |
| python | 1 | 939 tests, 1 failure |
| rust-suite | 0 | 895 units, 13,191 passed, 0 failed, 28 ignored |
| probes (two) | 0 | |

The failure is `test_gate_slot_lane.Rule`
`.test_a_short_job_overtakes_queued_audits_and_a_draining_suite`: a short job
held `short/1` where the test expects `short/0`. This card changes nothing under
`scripts/`. The same file then passed three times out of three, and the whole
Python suite passed on a rerun (exit 0, 939 tests). The cause was not found;
other cards' jobs were running during the gate.

Not completed: the audit of the whole Lean tree (`check_lean_audits.py`). Its
cold build was killed at the 12 GiB memory cap (exit 137) while it compiled a
module this card neither changes nor reaches; the module was not identified. The
gate's scoped step built every module that imports a changed one and ran their
four audits.

Also run: the changed modules and their three audits on Lean 4.37.1, exit 0; Clippy for
`x86_64-pc-windows-msvc` on `qcore-core` and `qcore-compiler`, exit 0 (lint only;
no Windows run); `gen_decision_vectors.py --check`, `gen_rule_docs.py --check`,
`apply_amendments.py --check` and `check_report_hygiene.py`, all passing. The
LLP64 fixture scan counts nothing.
