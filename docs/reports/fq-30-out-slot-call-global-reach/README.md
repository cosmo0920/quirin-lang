# FQ-30: OUT-SLOT-CALL-GLOBAL-REACH

**Increment.** Card FQ-30 (USER DIRECTION 2026-12-13 "Launch a card for the
remaining named followups"; base `7990ad584`; implementation `0271d50b8`)
discharges the slice of OUT-SLOT-CALL-GLOBAL-REACH that the gateway can read.
Rule 11r(8) read only a call's actuals. So `static char *g; static void
reset(void) { g = 0; } int r(char **buf) { … *buf = data; reset(); return 0;
}` kept its bound out slot and `r` was `Safe`, although a caller may pass
`&g`, and `reset` then overwrites the slot.

New gateway rule 11ra (`legacy_out_slot_global_reach.rs`, read by
`Frame::writes`) classifies every function a call names, its callee and
every function designator in it:

* *bodiless*: excluded under the stated premise P-BORROW-FRAME for out slots;
* *global-free*: one body, and every body reachable from it mentions only
  automatic objects and pointer-free reads of non-automatic ones, with no
  indirect call; excluded;
* *reaching*: everything else.

A bound slot is kept only when no actual reaches and every named function is
excluded. A reaching body, an indirect call, a name with several bodies, and
a call the AST does not read all poison the slot the way 11r(8) does: the row
goes back to its uncontracted reading and nothing is accused.

`QCore.OutSlotCallGlobalReach` holds 14 audited theorems. The single-source
vectors `out_slot_call_global_reach.vectors.json` (16 rows) add 2 more.

**Measured movement:**

* The new locked suite (15 cases) moves 7 rows `Safe` -> `Unknown` against
  the hook-disabled reading.
* Two adversarial cases enrol the rule; both are `Safe` without it.
* No existing suite, lock or pin moves.
* The census of two `current` reports (Fluent Bit 046accf6; 1,172 and 1,171
  `Safe` rows) finds no `Safe` row with a pointer out slot bound across any
  call, so no route row is predicted to move.

**Left open:**

* listing the premise among the rows' assumptions
  (OUT-SLOT-CALL-GLOBAL-REACH-PREMISE-LISTING);
* a store by name to a file-scope object in the slot's own body
  (OUT-SLOT-DIRECT-GLOBAL-STORE, probed `Safe`);
* reach through a pointer loaded from a `const` pointee
  (OUT-SLOT-CONST-POINTEE-DEEP-REACH).

## Check before building

`git log --oneline 7990ad584 --grep OUT-SLOT-CALL-GLOBAL-REACH` is empty. The
follow-up is still in `named_followups`, and its text matches the triage
(FT-4, row 17, effort `M`). Rule 11r(9) (`legacy_out_slot_fresh_object.rs`)
and rule 11r's text both still deferred file-scope reach to it. A probe on
the base reproduced the gap: the `reset` shape above, and the same shape
reached transitively through a helper, were both `Safe` for `r`.

The sibling card CB-1 (`card/cb-1-out-parameter-sink`, rule 74q, read with
`git show`, not merged) changes `legacy_transfer.rs`'s unsanctioned-store arm.
This card does not touch `legacy_transfer.rs`. The two rules meet only in
that a slot 11ra poisons is refused by the existing store reading, which 74q
then reads.

## What changed, file by file

- `crates/qcore-c-gateway/src/legacy_out_slot_global_reach.rs` (new):
  - `Callee` (`Bodiless`, `GlobalFree`, `Reaching`, `Indirect`, `Ambiguous`,
    `Unread`), with `callee_excluded` and `keeps`;
  - `Mention` (`Automatic`, `PointerFreeStaticRead`, `StaticOther`,
    `IndirectCall`) with `mention_excluded`;
  - `Reader`, which reads each body once per analysis and walks the closure
    of direct calls and function designators. It is not memoised during the
    walk, so a cycle cannot certify a writer.
- `crates/qcore-c-gateway/src/legacy_out_slot_call_write.rs`:
  - each `Call` carries `callees`;
  - `Frame::writes` keeps a slot only when `global_reach::keeps` holds;
  - with no AST call on (or matching) a node's lines, the call is `Unread`
    and poisons whatever its positions. Before this card, such a call with
    only `Out` positions, or none, kept the slot.
  - The now-unused `Applied::positions` field is removed. This is behaviour
    preserving: it was read only by the two fallbacks above.
- `crates/qcore-c-gateway/src/typed_access_path.rs`: `IndirectCallUnit::bodies`
  (additive).
- `crates/qcore-c-gateway/src/legacy_out_slot_fresh_object.rs`: doc comment
  only (file-scope reach is now rule 11ra's).
- `crates/qcore-c-gateway/tests/out_slot_call_global_reach.rs` (new) and its
  lock `locks/out_slot_call_global_reach.verdicts.lock`.
- `crates/qcore-c-gateway/tests/unit/legacy_out_slot_global_reach.rs` (new):
  - the vector binding;
  - body-reading tests over Clang AST fragments (a pointer-free read, a
    write, a pointer read, an address, a `static` local, a formal, call and
    designator names, an indirect call).
- `crates/qcore-c-gateway/tests/vectors/out_slot_call_global_reach.vectors.json`
  (new) and the generated `proof/QCore/Vectors/OutSlotCallGlobalReachVectors.lean`.
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`: two
  cases, `out-slot-call-file-scope-writer` and `out-slot-call-transitive-writer`.
- `crates/qcore-c-gateway/tests/support/rule_entry_points.rs`: rule `11ra` ->
  `out_slot_call_write::global_reach::keeps`.
- `proof/QCore/OutSlotCallGlobalReach.lean` and
  `proof/AuditOutSlotCallGlobalReach.lean` (new); `proof/QCore.lean`
  (generated imports).
- `docs/agents/rules/11ra.md` (new); `docs/agents/rules/11r.md`:
  - (8) carries an "Amended by rule 11ra" sentence;
  - (9)'s deferral now names rule 11ra;
  - `gateway.md` and `README.md` were regenerated.

Nothing under `compiler/src` changes. Under `crates/*/src`, the change is the
new rule, its hook in `Frame::writes`, one additive accessor, and a
doc-comment edit.

## Theorems

`QCore.OutSlotCallGlobalReach` reuses `QCore.OutSlotCallWrite`'s `Reach`,
`Abs`, `Val` and `admits`.

- `no_kept_call_designates`: under the premises (an excluded actual
  designates nothing, and an excluded callee's own writes designate nothing),
  a kept call leaves the slot's object untouched.
- `transfer_sound`: every value the call can leave is admitted by the
  post-state.
- `a_reaching_callee_poisons`: any non-excluded named function turns a bound
  slot `ambiguous`.
- `an_unread_call_poisons`: an unread call never keeps a slot.
- `kept_only_when_all_excluded`: a bound slot survives only if every actual
  and every callee is excluded.
- `agrees_with_eleven_r_eight`: with every callee excluded, the transfer is
  11r(8)'s.
- `refines_eleven_r_eight`: the rule only adds poisoning.
- `the_old_reading_is_unsound`: 11r(8)'s transfer alone admits a run where
  the slot claims a site and holds data (`reset`).
- Decided instances: `the_reset_shape_poisons`,
  `a_bodiless_scalar_call_keeps`, `a_global_free_helper_keeps`.
- `classify_global_free_iff`: a single body is global-free exactly when every
  mention of every reachable body is excluded.
- `a_static_mention_reaches`, `an_indirect_call_reaches`.
- `keep_vectors_hold` (12 rows) and `mention_vectors_hold` (4 rows),
  generated from the vectors file.

The premises are carried as `Premises` hypotheses and are not proved:

* P-BORROW-FRAME for out slots;
* the global-free body reading;
* trust boundary 28.

Audit: 16 `#print axioms` lines, depending only on `propext`,
`Classical.choice` and `Quot.sound`, with no project axiom, no `sorry` and no
warning.

## Rust binding and controls

`decision_vectors_hold` asserts `keeps` and `mention_excluded` against both
tables, and `harness.finish()` checks that every table was exercised.

The locked suite measured with `keeps` forced to 11r(8)'s reading (the hook
disabled; scratch edit, reverted) against the tip:

| Case | Hook off | Tip |
|---|---|---|
| `reset_writes_file_scope` (`r`) | `Safe` | `Unknown` (store refusal) |
| `reset_writes_file_scope_caller` (`w`) | `Safe` | `Unknown` (`call to uncontracted function `r` in branch condition`) |
| `transitive_writer` | `Safe` | `Unknown` |
| `callback_designator_of_a_writer` (`pick(reset, 1)`) | `Safe` | `Unknown` |
| `static_local_write` (`static int n; n++;`) | `Safe` | `Unknown` |
| `pointer_global_read` (`return g != 0;`) | `Safe` | `Unknown` |
| `address_of_file_scope` (`x_memset(&g, …)`) | `Safe` | `Unknown` |
| `indirect_call_in_helper` (`run(reset)`, `run` calls `cb()`) | `Unknown` (uncontracted `run`) | `Unknown` (same, plus the store refusal) |
| `global_free_helper`, `global_free_helper_caller`, `pointer_free_global_read`, `transitive_global_free`, `bodiless_scalar_call`, `writer_before_the_slot_store`, `writer_on_the_unwritten_path` | `Safe` | `Safe` |

The adversarial cases `out-slot-call-file-scope-writer` and
`out-slot-call-transitive-writer` are `Safe` with the hook off (the harness
reports `SOUNDNESS REGRESSION`) and `Unknown` at the tip.

`static_local_write` and `pointer_global_read` show that the rule is
conservative. A `static int` counter cannot be a `char *` slot, and reading
`g` writes nothing, but the reading does not tell types or reads apart. See
Findings.

## Census

The census script is [`census/census.py`](census/census.py) ([`run.sh`](census/run.sh)).
It adapts OUT-SLOT-CALL-WRITE-ALIASING's archived `ast_census.py`. For every
`Safe` row of a report, and every summary a row reads, it reads the
preprocessed unit and then Clang's AST. It lists:

* stores through a formal;
* `T **` formals handed to a call;
* the calls after the first store (or in a loop holding one), each actual
  classified.

Stage 2 is new. It takes each call whose every actual 11r(8) excludes, and
classifies the functions that call names over the unit's full AST, as rule
11ra does.

This host holds no `build/cycle19` inputs, so the pinned corpus, system and
slice routes cannot be read here. Two `current` reports were read instead,
both over the main checkout's Fluent Bit 046accf6 preparation (read-only):

| Report | `Safe` rows | functions read | storing through a formal | pointer out slot | slot bound across a call 11r(8) keeps | poisoned by 11ra |
|---|---:|---:|---:|---:|---:|---:|
| main `2c60986b0` (`private/measure-main-2c60986b0/run`, sha256 `4491e42f…82f2`; an ancestor of the base) | 1,172 | 1,720 | 46 | 4 | 0 | 0 |
| card branch r12h `abf592a93` (`run-tip`, sha256 `0ae96f48…fb3df`; the most recent full report on the host) | 1,171 | 1,740 | 47 | 4 | 0 | 0 |

The four pointer-out-slot rows (`cio_memfs_content_copy`,
`cio_utils_read_file`, `rd_slice_reader`, `rd_slice_peeker`) make no call
after the store at all. That matches OUT-SLOT-CALL-WRITE-ALIASING's census,
less `cio_file_content_copy`, which 11r(8) already refuses. The outputs are
[`census/current-2c60986b0.json`](census/current-2c60986b0.json) and
[`census/current-r12h-abf592a93.json`](census/current-r12h-abf592a93.json).

**Prediction:** no row moves on any route. The pinned corpus expectations run
in the scoped gate's Rust suite. The change to the `Unread` fallback cannot
be censused from source; the gate's pinned suites are its measurement.

## What stays open

- **OUT-SLOT-CALL-GLOBAL-REACH-PREMISE-LISTING** (registered). P-BORROW-FRAME
  for out slots is stated in rules 11ra and 11r(8) but not listed in the
  assumptions of the rows that rest on it: rows keeping a bound slot across a
  call to a bodiless function. Listing it needs a premise carriage across
  every route that sanctions slots: W4 `Out` summaries, 11r(4), (6) and (7)
  classes, 12s(2) rows and declared `resource_out` bodies. That carriage is
  what 11r(7)'s `effective_type::with_premise` does for one route. The census
  found no `Safe` row that rests on it today.
- **OUT-SLOT-DIRECT-GLOBAL-STORE** (registered). In `*buf = data; g = 0;`,
  the slot's own body writes a file-scope `g` by name after the slot store,
  and the slot is kept. Probe on the tip: `r` is `Safe`. A direct store is not
  a call, so 11ra does not read it.
- **OUT-SLOT-CONST-POINTEE-DEEP-REACH** (registered, found by reading).
  11r(8) excludes a pointer-to-`const` actual on the premise that the callee
  does not write *through it*. A callee can still load a pointer member from
  the `const` object and write through that. Not probed.

## Findings

1. The rule is conservative by design. It does not use type distinctness:
   an `int` global can never be a `char *` slot without an effective-type
   premise that 11r(7) applies only to a typed store. It does not separate
   reads from writes: reading a pointer global writes nothing.
2. Fluent Bit's `flb_log_check` (`flb_log.h`) reads the thread-local
   `flb_worker_ctx` pointer and passes it to the bodiless
   `flb_worker_log_level`, so it reads as *reaching*. Any `flb_error`,
   `flb_warn`, `flb_info` or `flb_debug` after a slot store will therefore
   poison the slot. Neither census found such a row today.
3. CB-1's rule 74q and this rule meet only in sequence: 11ra makes a slot
   store refused, and 74q reads that refusal.

## Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_out_slot_call_write.rs` (any card
  touching 11r(8) and (9));
- `tests/fixtures/adversarial_never_safe.json` and
  `tests/support/rule_entry_points.rs` (CB-1 appends to both);
- generated `proof/QCore.lean`, `docs/agents/gateway.md`,
  `docs/agents/README.md` and `docs/reports/INDEX.md`.

## Gate

| Step | Command | Exit | Counts / log |
|---|---|---|---|
| Lean module and audit | `gate_slot.py lean -- python3 scripts/gate_lean.py --module QCore.OutSlotCallGlobalReach --audit AuditOutSlotCallGlobalReach.lean` | 0 | 2 targets, 1 audit (16 theorems) |
| Related suites (21 binaries) | `cargo test -p qcore-c-gateway --test …` (out-slot, summary, retention and relational suites, adversarial) | 0 | all passed |
| New suite and lock | `gateway_verdicts.py sync --suite out_slot_call_global_reach` | 0 | 15 cases |
| Lib units | `cargo test -p qcore-c-gateway --lib -- global_reach out_slot` | 0 | 21 passed |
| Lock check | `python3 scripts/gateway_verdicts.py check --base 7990ad584` | 0 | 17 locks, 316 tests |
| Clippy (Linux) | `cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` | 0 | |
| LLP64 scan | `llp64_fixture_scan.py --stdin` (and `--strict`) over the changed tests | 0 | 0 counted |
| Generators | `gen_rule_docs.py --check`, `gen_decision_vectors.py --check` | 0 | 312 rule files, 28 vector files |
| Clippy (Windows target) | `CARGO_TARGET_DIR=private/win-target cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings` | 0 | 0 warnings |

The scoped gate (`sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 7990ad584 --out <worktree>/private/gate`) ran on tip `db0a3e74d` and
was stopped by the card, incomplete, after about 1 h 20 min. Its
`rust-suite` step was still waiting in the shared audit queue (position 6, 5
jobs ahead, unchanged for over an hour). The steps that ran:

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | `third_party/libevent` at `d82464a2` |
| fmt | 0 | |
| Clippy | 0 | |
| Lean (whole `check_lean_audits.py`, root changed) | 0 | 661 audits passed |
| Python | 0 | `OK` |
| rust-suite | not run | queued; stopped |

The Rust suite is the integrator's to run on the merged tip. The touched
suites above (21 related binaries, the new suite, the adversarial corpus and
the lib units) passed.

## Integration fix (FQ8)

The card's lib run was filtered (`-- global_reach out_slot`, 21 tests). The
whole lib suite on the FQ8 merged tree failed four unit tests, and the card's
own lib binary fails them too, so this is the card's change, not a
cross-card one:

- `legacy_summary::tests::forwarded_output_callers_keep_leak_and_slot_alias_obligations`;
- `legacy_summary::tests::immutable_out_aliases_and_chains_keep_original_caller_slots`;
- `legacy_summary::tests::aliased_out_callers_still_discharge_distinct_fresh_outputs`;
- `owned_out_formal::tests::only_an_every_exit_delivery_publishes_an_out_summary`.

These tests analyse a source without entering it for Clang. Rule 11ra(2)
reads such a call as `Unread`, and it poisons a bound slot whatever the
call's positions. So `*out = q_alloc();` and `q_make(a); q_make(b);` no
longer publish an `Out` summary on the token-only path, and the rows go
`Safe` → `Unknown`. That move is in the sound direction, and it is the
rule's stated reading (`an_unread_call_poisons`). The rule is unchanged.

The tests now enter the source for Clang (`typed_access_path::enter_source`).
They prepend the fixture's prototypes on the same line, so no line moves,
and assert their original expectations through 11ra's AST reading: the
callees are bodiless or global-free, so the slots are kept. They skip only
where no Clang is available. The refusal arms are unchanged.
`cargo test -p qcore-c-gateway --lib` then passes: 1,872 passed, 2 ignored,
no Clang skip.
