# CB-2: member store under a predicate correlated with the allocation

Card CB-2 of the custody-breakage set (user direction 2026-12-14, "We have
some custody breakage paths so we need to fix them"), on the user-supplied
evaluation of 11 Fluent Bit processor leak findings, rows 2-5. Base
`31a4bc13c`, implementation `84ac2a136`. Gateway rule
[11qc](../../agents/rules/11qc.md), Lean `QCore.CorrelatedGuard`. The
reproduction and attribution were committed first, in
[PREDICTION.md](PREDICTION.md) (`ee116ebe4`).

## Increment

Route G joined the arms of
`if (resize == FLB_TRUE && count > 0) { buf = flb_calloc(...); ... }`, so
the later `if (resize == FLB_TRUE) { ...; state->buf = buf; }` carried the
fresh buffer to `return 0` on its false edge and reported a leak no
execution has. Rule 11qc drops such an identity from that false edge when
both tests are outermost statements whose pure conjuncts over
frame-protected slots entail each other token for token, nothing between
them writes the second test's operands, the body has no jump, `setjmp`,
`volatile`, `__block` or `asm`, neither test is on a CFG cycle, and every
producer of the identity is reached only through the first test's true
edge. It drops a site only where the state mentions it in its resource,
pointer and nullable maps alone, and never removes a refusal.

## Attribution: part (a), not part (b)

The leak leaf came from the guard correlation (part (a)). The member store
(part (b)) is not what produced it: the same body with the store made
unconditional is `Safe` at base (rule 38k admits the hand-off), and with the
correlation decided the store's refusal stays and the row is `Unknown`. For
all four reported entries (two distinct leaves per function, rows 2/4 and
3/5 being duplicates) part (a) is load-bearing; part (b) is not reached. In
the measured bodies, part (b) cannot be admitted by the existing rules: the
place is released before the store (`flb_free(state->last_hist_buckets)`,
rule 38i's `member-release-through-formal`) and read after it
(`memcpy(state->last_hist_buckets, ...)`), which rule 38k refuses
(`mes_refuse_place_used`). So per the card's option (b) it stays refused by
name, recorded on `MEMBER-EFFECT-STORES-BORROWED-USE-AFTER`.

## Measurement

`quirin-audit current --selection scripts/selection.json`
([run.sh](scripts/run.sh)) over the three units (the CB-2 file and the two
true-positive controls) through `gate_slot.py audit`, base binary
`31a4bc13c` and tip binary `84ac2a136`, on this host's `private/fb-1a9b0d532`
preparation. Fluent Bit `1a9b0d532` is an ancestor of `26af7778b95`, and
`git diff 1a9b0d532 26af7778b95` is empty for
`plugins/processor_{cumulative_to_delta,labels,opentelemetry_envelope}`.
Two deviations from the evaluated `--fb-plugin` run, both recorded:
- no 26af7778 preparation exists in this worktree (a full clang build), so
  the identical-source ancestor's was used;
- `--library-providers contract/profiles/fluent-bit/core-library-providers.json`
  was dropped: its checker packages (`checkers/cmetrics-check`) are not
  built in this worktree, so both runs with it exited 1 (QI014) before any
  analysis. The leak mechanism is gateway-local (flb_calloc, flb_free), and
  the base run reproduces the evaluated leaves exactly.

Compact rows and report digests: [artifacts/narrow-rows.json](artifacts/narrow-rows.json).

| | Safe | Unknown | Unsafe | leak leaves |
|---|---|---|---|---|
| base `31a4bc13c` | 26 | 102 | 6 | 8 |
| tip `84ac2a136` | 26 | 106 | 2 | 2 |

`unknown_alias` (123) and `unsupported` (527) leaf counts are equal on both
sides. Exactly four rows moved (two functions, each in both
configurations); every other row is byte-identical.

### Per-site table

| site (26af7778 lines) | base verdict and leaf | tip verdict and leaf | reason |
|---|---|---|---|
| `series_state_update_histogram`, rows 2/4 | provisional Unsafe: `leak` :404 <- :380; refusals :388 (member-release-through-formal), :391 (store) | Unknown: refusals :388, :391; no leak | 11qc: `resize_buckets == 1` false edge drops the :380 array |
| `series_state_update_exp_histogram`, rows 3/5 | provisional Unsafe: `leak` :497 <- :440 and :497 <- :447; refusals :458, :461, :467, :470 | Unknown: refusals :458, :461, :467, :470; no leak | 11qc, two pairs (`resize_positive`, `resize_negative`) |
| control `metrics_add_kvlist` (otel_envelope.c) | provisional Unsafe: `leak` :223 <- :217 | unchanged | no correlated pair (guard operand `var` rewritten in the arm) |
| control `process_label_modification_kvlist_setting` (labels.c) | provisional Unsafe: `leak` :318 <- :305 | unchanged | acquisition inside `flb_config_map_foreach`, not outermost |

The `:447` leaf (negative buckets) was reported by the analyser but not
listed in the evaluation; it is the same mechanism and is withdrawn too.
No provisional `Unsafe` here is an upstream defect claim.

## What changed

- `crates/qcore-c-gateway/src/correlated_guard.rs` (new): premises G1-G6,
  `read_conjuncts`, `read_operator_run`, `entails`, `body_admits`,
  `prunable_sites`; unit tests, `rule_11qc_run_vectors_hold`.
- `crates/qcore-c-gateway/src/legacy_correlated_guard.rs` (new): parser half
  (`read`), pairing (`settle`), G6 (`prunes`), the false-edge `refine` and
  its `plain` guard.
- `legacy_c.rs`: `Statement::If.correlation`, `LegacyCfg.correlated_guards`
  (serde default, omitted when empty), the parser hook and the `settle`
  call after rule 11h's volatile settlement.
- `legacy_cfg_builder.rs`: `build` also returns the guarded branch nodes.
- `legacy_transfer.rs`: `TransferContext.correlated_prunes` and the edge
  hook in the work list; `legacy_joined_leak_witness.rs` (rule 84's replay)
  and `legacy_leak_witness.rs` (census) apply the same hook.
- `correlation: None` in the other `Statement::If` constructors
  (`legacy_keep_or_deliver.rs`, `legacy_out_slot_rewrite.rs`,
  `legacy_return_ternary.rs`, `legacy_typed_residuals.rs`,
  `legacy_value_connective.rs`); `correlated_guards` in every `LegacyCfg`
  literal (`legacy_joined_provenance.rs`, `legacy_storage_duration.rs`,
  four test files).
- Tests: `tests/correlated_guard.rs` (new, 6 positive and 12 negative
  controls) with `tests/locks/correlated_guard.verdicts.lock` (18 cases,
  Safe cases cite rule 11qc); three adversarial never-Safe cases in
  `tests/fixtures/adversarial_never_safe.json`, enrolled in
  `tests/support/rule_entry_points.rs`.
- Lean `proof/QCore/CorrelatedGuard.lean`, `proof/AuditCorrelatedGuard.lean`;
  rule document `docs/agents/rules/11qc.md`; generated `proof/QCore.lean`,
  `docs/agents/gateway.md`, `docs/agents/README.md`, `docs/reports/INDEX.md`,
  `docs/reports/README.md`.

Changes under `crates/*/src` are semantic (a new refinement); no
`compiler/src` change. No existing pin, lock or expected outcome moved: the
whole scoped Rust suite passed unchanged.

## Theorems (`QCore.CorrelatedGuard`, 12 audited)

- `Atom.stable`, `holds_stable`: a pure conjunction's value depends only on
  its operands.
- `entailed_holds`: G3, the first conjunction true implies the second.
- `no_acquisition_on_the_false_edge`: under the premises, an execution on the
  second test's false edge did not acquire the site.
- `dropping_keeps_the_concrete_states`: the refined edge state still covers
  every concrete live set the edge has.
- `refine_only_removes`, `a_declined_pair_is_the_identity`,
  `another_edge_is_the_identity`: the refinement only removes, and is the
  identity when declined or off the false edge.
- `a_refusal_keeps_unknown`: a refused row stays `Unknown` whatever the
  refinement removes.
- `measured_shape_drops_the_leak`: the measured shape, with and without it.
- `run_vectors_hold`, `an_assignment_never_reads`: the operator-run reader;
  `runVectors` (16 rows) are bound to Rust's `read_operator_run`.

## Gate

Scoped card gate, `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 31a4bc13c --out private/gate` ([gate.json](gate.json)): exit 0, 8 steps.

| step | exit | counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy | 0 | |
| lean (all, `proof/` root changed) | 0 | 658 audits |
| python | 0 | 933 tests |
| rust-suite | 0 | 767 units, 11,150 passed, 0 failed, 25 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0 | |

Also: Windows-target Clippy (`--target x86_64-pc-windows-msvc`,
`qcore-c-gateway --all-targets`) exit 0; LLP64 fixture scan exit 0;
`gateway_verdicts.py check --base 31a4bc13c` OK (14 locks);
`apply_amendments.py --check` exit 0; `check_report_hygiene.py` passed.

## Open and follow-ups

- `CG20-SWITCH-AND-CORRELATION-PRECISION`: amended. This rule is one sound
  slice of its branch correlation; C05's shape, switch values, negated or
  disjunctive correlations and tests in loops or nested blocks remain.
- `MEMBER-EFFECT-STORES-BORROWED-USE-AFTER`: amended with these two rows,
  which now rest on the refused member replacement alone (old value
  released through the formal before the store, the place read after it).
- No `CUSTODY-BREAKAGE-*` entry is registered: both mechanisms have an
  existing entry.

## Files likely to conflict

`crates/qcore-c-gateway/src/legacy_c.rs` (`Statement::If`, `LegacyCfg`,
the `if` parse arm), `legacy_cfg_builder.rs`, `legacy_transfer.rs`
(`TransferContext`, the edge loop), `legacy_joined_leak_witness.rs`,
`tests/fixtures/adversarial_never_safe.json`,
`tests/support/rule_entry_points.rs`, and the generated
`docs/agents/gateway.md`, `docs/agents/README.md`, `proof/QCore.lean`,
`docs/reports/INDEX.md`, `docs/reports/README.md`.
