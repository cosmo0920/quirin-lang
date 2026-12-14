# CB-4: inline setter into the plugin context, released by the vtable

**Increment.** Card CB-4-VTABLE-EXIT-RELEASE (USER DIRECTION 2026-12-14, "We
have some custody breakage paths so we need to fix them"; evaluation rows 10
and 11). Fluent Bit's `processor_sampling` backend `cb_init`
(`sampling_probabilistic.c`, 26af7778 lines 40-61) allocates `settings` and
hands it to `sampling_set_context(ctx, settings)` (`sampling.h:133`, a
`static inline` store into `ctx->plugin_context`); teardown releases it
through the backend vtable (`sampling_conf.c:240` ->
`sampling_probabilistic.c::cb_exit`). Rule 70 reads the setter as a path
retention, rule 12t records `settings` at `ctx->plugin_context` and refuses
the exit (`retention-undecided`), and the exit's leak report still accused
the same identity: a false `Unsafe`. Rule 12t is amended: the leak of a
tracked identity a path holder retains at an exit is withheld behind that
refusal, so the row is `Unknown`, never `Safe`
(`QCore.RetentionPathExitLeak`). Route taken: preference 2 (refusal), see
below. Base `31a4bc13c`; [prediction](PREDICTION.md) committed first
(`6e8473cd2`).

## Reproduction and attribution

[PREDICTION.md](PREDICTION.md) holds both. In short: the gateway probe of the
site's shape is `Unsafe` at the base with the leaf `Leak` (acquisition at the
allocation, reported at `return 0;`) beside `a holder retaining `a pointer
this body tracks` may outlive this function's frame (retention-undecided)`.
The leak is not produced by a missing contract: rule 70's retention means the
setter takes no custody, so the identity is still live at the exit, and
`report_leaks` does not read rule 12t's records.

**Why preference 2.** Reading the setter call as the store it performs puts
it under rule 38k (the hand-off of a local into a member of a formal, `Safe`
under the stated premise `mes_caller_slot`). The direct-store twin of this
very body is `Unknown` at the base (rule 38k's H2: `settings` is a call
actual before the store), so even a sound setter-as-store reading leaves the
row `Unknown`, and the retained-by route accepts no declared lifecycle owner
for a path record (it refuses at the exit by design). A `Safe` reading needs
both the setter hand-off and a relaxed H2; that is
CUSTODY-BREAKAGE-SETTER-HANDOFF, registered.

## Per-site table

| Site (26af7778) | Base | Tip | Reason |
| --- | --- | --- | --- |
| `sampling_probabilistic.c::cb_init` (rows 10, 11) | see route run below | see route run below | the setter's retained identity is refused, not accused |
| gateway shape of the site (`setter_02_cb_init_shape`) | `Unsafe`: `Leak` + `retention-undecided` (probe) | `Unknown`: `retention-undecided` | rule 12t amended |
| bare setter (`setter_01_simple`) | `Unsafe`: `Leak` + `retention-undecided` (probe) | `Unknown`: `retention-undecided` | same |
| TP control `otel_envelope.c::metrics_add_kvlist` | see route run below | see route run below | no retention involved |
| TP control `labels.c::process_label_modification_kvlist_setting` | see route run below | see route run below | no retention involved |

The route rows are filled in from the narrow route run (next section).

## Route measurement

`quirin-audit current --selection` over `sampling.c`, `sampling_conf.c`,
`sampling_probabilistic.c`, `sampling_tail.c`, `labels.c` and
`otel_envelope.c` (a 26af7778 `git archive` configured as `prepare`
configures it, `private/fb-26af7778/`), base and tip release binaries,
through `gate_slot.py audit` (`private/run-narrow.sh`,
`private/cb4-selection.json`). Pending when this report was first committed:
the audit queue had not admitted it. The results are recorded in a follow-on
records commit.

## What changed

* `crates/qcore-c-gateway/src/retained_by.rs`: `exit_withholds_leak`
  (a `Site` object under a `Path` holder, no forwarded proof) and
  `EXIT_LEAK_VECTORS`, with the unit test binding them.
* `crates/qcore-c-gateway/src/legacy_retained_by.rs`: `exit_withheld_sites`,
  the route-G hook reading the state's records.
* `crates/qcore-c-gateway/src/legacy_transfer.rs`: at every exit the
  withheld sites join `exempt_sites` before `report_leaks`; the existing
  `report_exit` refusal of the same record is unchanged.
* `crates/qcore-c-gateway/tests/retention_path_exit_leak.rs` and its lock
  `tests/locks/retention_path_exit_leak.verdicts.lock` (new, 7 cases, rule
  citation 12t).
* `proof/QCore/RetentionPathExitLeak.lean`, `proof/AuditRetentionPathExitLeak.lean`;
  `proof/QCore.lean` regenerated.
* `docs/agents/rules/12t.md` amended; `docs/agents/gateway.md` regenerated.

## Theorems (`QCore.RetentionPathExitLeak`)

* `a_withheld_leak_is_refused`: a withheld leak always stands beside the
  record's exit refusal (`outlivesFrame`).
* `withholding_never_yields_safe`: an exit with a live identity is never
  `Safe`, withheld or not.
* `withholding_only_lowers_unsafe_to_unknown`: against the pre-amendment
  exit, the verdict is unchanged or moves `Unsafe` -> `Unknown`.
* `an_unheld_live_identity_still_leaks`, `a_frame_holder_keeps_the_leak`,
  `a_tracked_holder_keeps_the_leak`, `an_interior_record_keeps_the_leak`:
  every other identity keeps its leak.
* `the_setter_shape_is_unknown`: the site's record gives `Unknown`.
* `exit_leak_vectors_hold`: `exitLeakVectors` (= `EXIT_LEAK_VECTORS`).
* `withholdsRec_outlives` (lemma).

Bound to Rust by `EXIT_LEAK_VECTORS` (`exit_leak_vectors_bind_the_withholding`,
which also checks that a forwarded proof never withholds) and by the locked
suite. Premises unchanged: faithful extraction (constraint 28) and the
Lean-model-to-Rust correspondence by review.

## Controls (locked suite)

| Case | Verdict | Leaves |
| --- | --- | --- |
| `setter_01_simple` | Unknown | `retention-undecided` |
| `setter_02_cb_init_shape` | Unknown | `retention-undecided` |
| `control_01_no_setter_leaks` | Unsafe | `leak` |
| `control_02_unheld_second_allocation_leaks` | Unsafe | `leak`, `retention-undecided` |
| `control_03_released_while_held` | Unknown | `retention-released-while-held`, `retention-undecided` |
| `control_04_direct_store_handoff` | Safe | none (rule 38k) |
| `boundary_01_setter_on_one_arm` | Unknown | `retention-undecided` |

**Boundary.** Records join by union, so an identity held on one arm only is
withheld at the joined exit too (`boundary_01`): `Unknown`, never `Safe`, but
a leak on the other arm is no longer accused there.

## Findings (outside custody, report only; Fluent Bit is not changed)

* `sampling.c:158-160` discards the backend `cb_init`'s result.
* `sampling.c:143-147` frees `ctx` with a raw `flb_free(ctx)` instead of
  `sampling_config_destroy`.
* `sampling_probabilistic.c:43` declares `struct sampling_rule *settings` for
  a `struct sampling_settings` allocation (and `cb_exit` reads it back as
  `struct sampling_rule *`).
* `sampling_tail.c::cb_init` (26af7778 lines 844-848) returns `-1` when
  `flb_sched_ctx_get()` fails without freeing `settings`: a candidate true
  leak on a path where the setter has not run, which this card leaves
  reported.

## Follow-ups

* CUSTODY-BREAKAGE-VTABLE-CONTEXT: registered and retired by this card.
* CUSTODY-BREAKAGE-SETTER-HANDOFF: registered (a rule-70 setter call read as
  rule 38k's hand-off; with H2 relaxed for borrowed mentions before the
  store, the site could reach `Safe` under `mes_caller_slot`).
* FB-PLUGIN-CB-INIT-EXIT-CUSTODY: appended (the processor_sampling backend
  vtable `sampling_plugin.cb_init`/`cb_exit` is one more instance).

## Files likely to conflict

`docs/agents/rules/12t.md` (appended paragraph), `docs/agents/gateway.md`
and `proof/QCore.lean` (generated), `crates/qcore-c-gateway/src/legacy_transfer.rs`
(the exit block, three lines), `docs/reports/INDEX.md` (generated).

## Scoped card gate

Recorded in the follow-on records commit.
