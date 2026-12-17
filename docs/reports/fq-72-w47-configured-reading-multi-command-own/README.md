# FQ-72: an owned macro is undefined only where no command of the file defines it

Card FQ-72 discharges follow-up `W47-CONFIGURED-READING-MULTI-COMMAND-OWNED`
(recorded by W47-LOOP-OWNER-PREDEFINED-MACRO-ARMS, triaged by FT-2, effort S)
and amends gateway rule **10p**. Base `ab2109b6f`; implementation commit
`6eb1db430`. Nothing here is a verified race, a verified bug, an `Unsafe`
claim or an upstream defect claim.

## Increment

The configured thread-entry census reading (`thread_entry_census.rs`, the
`loop_owner_census` example) used to key a `.c` file compiled by several
commands by the **intersection** of their `-D` sets. It then used that
intersection both ways: as "defined" and as "defined by some unit" for the
owned `FLB_` prefix. A name that only some of the file's commands define was
therefore decided undefined, and the arm those commands compile was not
read. The reading now keeps one `-D` set per command. A name is decided
*defined* only when every command of the file defines it, and an owned name
*undefined* only when none does (the union). A file without a command is
still decided over every command. On the census this reads one more function,
`sampling_tail_bench_reconcile`, in the `#ifdef FLB_SAMPLING_BENCH` arm of
`plugins/processor_sampling/sampling_tail.c`, together with its 2 edges. No
site moves.

## Check before building

At base, the gap was still open. `compile_defines`
(`examples/loop_owner_census.rs`) folded each file's commands with
`intersection`, and `read_program_premised` passed the per-file set as both
`defined` and `defined_by_some_unit` of `MacroView`. The predefined-macro
layer (`loop_owner_predefined_macros.rs`) keeps both all/any per command,
as the follow-up says, so it was not affected.

## What changed

- `crates/qcore-c-gateway/src/thread_entry_census.rs`:
  - `BuildConfiguration::units` is now `BTreeMap<String,
    Vec<BTreeSet<String>>>`, holding one set per compile command.
  - A new helper, `every_and_some`, computes the intersection and the union.
    The per-file `MacroView` takes `defined` from the intersection and
    `defined_by_some_unit` from the union.
  - A file without a command, or with an empty list, reads over every
    command. That case was already a union over the files' sets. It now also
    sees names that only one command of a multi-command file defines, so it
    keeps more arms, never fewer.
  - The rule itself (`MacroView::defined`) is unchanged.
- `crates/quirin-source-analysis/examples/loop_owner_census.rs`:
  `compile_defines` pushes every command's set instead of intersecting them.
- The `loop_owner_coroutine.rs`, `loop_owner_predefined_macros.rs`,
  `loop_owner_instance_flow.rs` and `loop_owner_holder_region.rs` tests now
  wrap each fixture's single set in `vec![…]`. That is one command, read as
  before.
- `crates/quirin-source-analysis/tests/loop_owner_coroutine.rs` gains two
  control tests (below).
- `proof/QCore/LoopOwner.lean` and `proof/AuditLoopOwner.lean`: five
  theorems (below).
- `docs/agents/rules/10p.md` (regenerated into `docs/agents/gateway.md`):
  the configured-reading sentence now states the every/none rule.

Nothing changes under `compiler/src`. The change under `crates/*/src` is the
semantic fix above, confined to the configured census reading. That reading
is on no audit route: `read_program_configured`, `read_program_premised` and
`BuildConfiguration` are used only by the census examples and tests. The
condvar census and `sync_prepass` use the raw reading or `CensusFile`
alone.

## Lean

`QCore.LoopOwner` (audited in `AuditLoopOwner.lean`; no new audit module,
no placeholders, no project axioms) gains `decideOwned`, the owned rule over
a file's units (one per command). It has the same shape as
`decidePredefined`. `decideOwnedIntersection` models the earlier reading.

- `an_owned_decision_agrees_with_every_command`: the decision agrees with the
  name's definedness at every point of every command's unit.
- `a_name_one_command_defines_is_never_decided_undefined`.
- `a_name_every_command_defines_is_decided_defined`: precision is kept when
  the commands agree.
- `one_command_reads_as_before`: for a single command the new rule equals the
  intersection rule, so a file with one command cannot move.
- `the_intersection_reading_drops_an_arm_a_command_compiles`: the earlier
  rule decides `FLB_SAMPLING_BENCH` undefined over a plain and a benchmark
  command, although the benchmark command defines it. The new rule leaves it
  undecided.

The binding to Rust is the controls below. The correspondence is maintained
by review (constraint 28). `LoopOwner` has no decision-vector table, and the
census publishes no verdict, so `adversarial_never_safe.json` (gateway verdict
cases) does not apply.

## Controls

`nc_an_owned_macro_one_command_of_the_file_defines_keeps_its_arm` and
`nc_a_file_without_a_command_reads_over_every_command`:

| Commands of the file (`-D` sets) | Functions read |
|---|---|
| `{FLB_HAVE_LUA}`, `{FLB_SAMPLING_BENCH}` (negative control) | both arms: `bench_only`, `plugin_only`, `always` |
| `{FLB_SAMPLING_BENCH}`, `{}` | both arms |
| `{FLB_HAVE_LUA}`, `{}` (no command defines it) | `#else` arm only |
| `{}` (one command) | `#else` arm only, as before |
| `{FLB_SAMPLING_BENCH}`, `{FLB_SAMPLING_BENCH, FLB_HAVE_LUA}` (every command) | `#ifdef` arm only |
| a read file `#define`s the name | both arms |
| a header, one command elsewhere defining the name | its arm read |
| a header with an empty command list | read as a file without a command |
| a header, no command defining the name | arm dropped |

Mutation, measured once and not shipped as a harness: restoring the
intersection as `defined_by_some_unit` makes the negative-control test fail
(`loop_owner_coroutine.rs:657`). The source was then restored by rewriting
its bytes, and the round trip was asserted.

## Census measurement

I ran [`scripts/census.py`](scripts/census.py) against the prepared export
`private/fb-1a9b0d532` (Fluent Bit `1a9b0d532`; `quirin-audit prepare`, Clang
21). It runs the W47 census's paths, configured with `--owned-prefix=FLB_`
and no typed or predefined facts. The 90978ac6 export the follow-up measured
is no longer on the host, and main's pin `da48bebb` has no prepared export.
The census is not a production verdict, so the prepared revision is used and
stated. Three readings:

- **base**: the release `loop_owner_census` built from `git archive
  ab2109b6f`;
- **tip**: the same example built at `6eb1db430`;
- **control**: the tip binary over a database in which every file's commands
  are replaced by one command defining their intersection, which is the
  earlier reading.

| Reading | sites | functions | edges | JSON |
|---|---|---|---|---|
| base | unchanged | 12,836 | 39,788 | `e673862b…` |
| control | equal to base | 12,836 | 39,788 | `e673862b…`, byte-identical to base (the function list too) |
| tip | equal to base | **12,837** | **39,790** | `075c51d2…` |

**Attribution** ([artifacts/functions.diff](artifacts/functions.diff)): the
only movement is `function sampling_tail_bench_reconcile` and its two edges
(to `reconcile_and_create_ctrace_legacy` and `_optimized`), defined at
`plugins/processor_sampling/sampling_tail.c:749-750` under `#ifdef
FLB_SAMPLING_BENCH`. Only the `flb-bench-processor_sampling` target's command
defines that name, and its caller is `benchmarks/`, which the census does not
read. At this export 7 census files have commands that disagree on an owned
name ([artifacts/disagreements.json](artifacts/disagreements.json)): the
three `processor_sampling` files (`FLB_SAMPLING_BENCH` and 11 `FLB_HAVE_*`),
`src/flb_pack.c`, `src/flb_network.c` and `src/flb_input_ingest.c`
(`FLB_CORE`, `FLB_DUMP_STACKTRACE`), and
`plugins/processor_metrics_selector/selector.c` (`FLB_TEST_CMT_CAT_WRAP`).
Of those names, only `FLB_SAMPLING_BENCH` is tested by a conditional
directive in those files, and the diff shows no other movement in any file.
That matches the follow-up's size: 1 tested name in 1 file, 0 sites. The
digests are in [artifacts/census.json](artifacts/census.json) and
[artifacts/inputs.sha256](artifacts/inputs.sha256).

No production verdict, lock, pinned expectation or contract changes, so no
corpus or arbiter run is due.

## Open

Nothing remains of this follow-up, and no new follow-up is registered.

## Files likely to conflict

- `crates/qcore-c-gateway/src/thread_entry_census.rs` (`BuildConfiguration`,
  `read_program_premised`)
- `crates/quirin-source-analysis/examples/loop_owner_census.rs`
- the four `crates/quirin-source-analysis/tests/loop_owner_*.rs` constructors
- `proof/QCore/LoopOwner.lean`, `proof/AuditLoopOwner.lean` (appended at the
  end)
- `docs/agents/rules/10p.md`, `docs/agents/gateway.md` (generated)
- `docs/reports/INDEX.md` (generated)

## Gate

The scoped card gate is `scripts/gate_scope.py --base ab2109b6f`, run on
`b06f8cd42` through `env.sh`, with logs in the worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | |
| fmt | 0 | |
| clippy (`-D warnings`) | 0 | |
| lean (scoped: `QCore.LoopOwner`, `QCore.LoopOwnerCoroPlugin`, `AuditLoopOwner.lean`) | 0 | 2 targets built, 1 audit |
| python | 0 | 938 tests OK |
| rust-suite | **not run** | still queued after more than 1 h in the shared slot queue (position 3, behind two other cards' suites and an audit `prepare`); the gate was stopped under the brief's one-hour rule |
| probes | not run | they follow the rust-suite |

Run separately:

| Command | Exit | Counts |
|---|---|---|
| `gate_slot.py lean -- check_lean_audits.py` | 0 | 693 Lean audits passed |
| `cargo test -p quirin-source-analysis --test loop_owner_coroutine --test loop_owner_predefined_macros --test loop_owner_instance_flow --test loop_owner_holder_region --test loop_owner_census` (build lane) | 0 | 12 / 22 / 23 / 16 / 11 tests passed |
| Windows clippy (`--target x86_64-pc-windows-msvc`, `-p qcore-c-gateway -p quirin-source-analysis --all-targets -D warnings`) | 0 | |
| LLP64 fixture scan over the changed crate files | 0 | 0 counted |
| `apply_amendments.py --check` | 0 | |
| `check_report_hygiene.py` | 0 | |
