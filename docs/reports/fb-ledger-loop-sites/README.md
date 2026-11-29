# FB-LEDGER-LOOP-SITES: rule 92 over the backlog's list iteration

Card FB-LEDGER-LOOP-SITES, 2026-11-29, the follow-up FB-BACKLOG-ACCOUNTING
(r82) registered. USER DECISION 2026-11-29: launch this card. Base
`1c948fa14` (integrate/r91, with r96's log-argument reading). Commits: probe
`8190cbf69`, prediction `a5c7a0c12`, semantic `b7f08c6c2` (the measured
tip), records after.

## 1. Probe (base)

`sb_remove_chunk_from_segregated_backlog` discharges its ledger inside a
`mk_list_foreach_safe` iteration with `break` (`sb.c:217-246`). The fixture
`crates/qcore-c-gateway/tests/fixtures/fb_046accf6/sb_remove_chunk.c` is its
definition as the pinned production build preprocesses it (its own compile
command, `-std=gnu17`), with blank lines and line markers dropped.
[scripts/pinned_text.py](scripts/pinned_text.py) (FB-MBL-PINNED-BODIES' script,
adapted to pick the definition over the unit's forward declaration)
re-derives it and compares byte for byte
([artifacts/pinned-text.json](artifacts/pinned-text.json): identical; source
`705012c1…`, fixture `5433c4e5…`). The test prelude declares the pinned
unit's record layouts and the callees (`flb_log_check` and `mk_list_del`,
static inline in the unit, are declared functions as in every rule 92
fixture).

Route T at base, through rule 92's ordered import (`import_ledger_functions`,
with `flb_output_name`'s body), refuses the whole function at the loop, and
so does every loop fixture (`ledger_loop_sites.rs`,
`probe_route_t_refuses_the_list_iteration_at_base`):

> typed-source control `loop for` has a back-edge, and the legacy
> typed-source consumer supplies no invariant or summary for it (CG27); not
> a canonical scan: scan loop requires a local increment

The fixtures, all over the pinned header and element binding: one discharge
per matching element then `break` (the admitted shape), and the near misses
in section 3.

## 2. The reading

**Route T's region import** (`typed_source_list_iteration.rs`, the child
module `typed_source::list_iteration`). Only rule 92 asks for it
(`ledger_loop::import_ledger_iteration`); every other T entry keeps rule
11l's back-edge refusal byte for byte, and no control admission may list a
back-edge form. It recognises, on the typed AST:

* a `void` function whose body is declarations without initialisers (one
  local each), then one `for` as the last statement;
* the safe iteration header `for (C = (H)->next, N = C->next; C != (H); C =
  N, N = C->next)`: `C`, `N` distinct locals of the `next` link's pointer
  type, both `H` one head built from a parameter, member accesses and `&`
  (rule 5l(1)'s family, read on the typed AST rather than 5l's token
  spelling);
* the element binding as the body's first statement, `E = ({ const
  typeof(..) *__mptr = (C); (T *)((char *)__mptr - __builtin_offsetof(T,
  F)); })` with `E` a local of type `T *` (rule 5l(2)'s `container_of`).

The rest of the body is the **region**. T's ordinary importer reads it under
`LEDGER_ADMISSION` and a control admission listing only `break`, with the
function's parameters and `E` as one more parameter: untracked list memory,
as 5l binds it. A region path whose `break` is pending at its end (or that
ends in a nonreturning call) leaves the loop and then returns, since the
loop is the last statement of a `void` function. One that falls off the end
continues to the next iteration. A `break` taken by an inner `do … while
(0)` does not leave the loop.

**Rule 92's composition** (`ledger_loop.rs`, `check_ledger_iteration`):

* every region path passes rule 92's per-path reading, so pairing is per
  iteration;
* a region path carries at most one transition and at most one unlink, and
  an unlink only of the current element (`&E->F`);
* a transition or an unlink only on a leaving path (`path_admitted`).

A run of the loop is any number of continuing iterations, then at most one
leaving iteration, or none when the list runs out. Continuing iterations
change neither the ledger nor the list, so the loop's ledger effect is the
join of no change and each leaving path's one transition (`outcomes`): zero
or one discharge. The at-most-once property rests on the `break` alone. It
does not depend on the list's integrity, the list's length or termination:
nothing is unrolled and no bound is assumed, and a run that never leaves
changes nothing. Premises are rule 92's (P-LEDGER-EXCLUSIVE,
P-LEDGER-CALLEES, P-LEDGER-ABI, trust boundary 28) and rule 5l's
P-ILI-BODY, here checked rather than assumed: the region may not name the
cursors at all.

Rule 5l's own reading is a custody reading on the legacy token route (G).
Its recognisers work on G's parse, not on Clang's typed AST, so they could
not be called from route T. The card reuses 5l's shapes and premises, and
reads them on the typed AST as a region import.

## 3. Kept refused (pinned)

| Near miss | Refusal |
|---|---|
| no `break` (one discharge per matching element) | *changes on a list-loop iteration path that does not leave the loop* |
| a discharge outside the match, before or after it | *not paired one-to-one with the list operations on a path* |
| the iterated list handed to a call (`mk_list_add(.., &backlog->chunks)`) | *the body hands the iterated list to a call* |
| a store to a list node's links (`backlog->chunks.next = ..`) | *the body stores to a list node's links* |
| the saved successor unlinked (`mk_list_del(tmp)`) | *the body uses the cursor or the saved successor* |
| two unlinks and two discharges in one iteration | *changes more than once in one iteration of a list loop* |
| the discharge paired with an unlink of another node | *paired with an unlink of something other than the current element* |
| a doubled discharge (r96's mutation control) | *not paired one-to-one* |
| a list iteration nested in the body | the back-edge refusal, from the region's control admission |
| a plain (unsaved-successor) iteration; an iteration inside an outer loop | *the loop header is not the safe list iteration …* |
| an effect before the loop, an initialised declaration, a statement after the loop | named shape refusals |
| `return` or `continue` in the body; a write to `E` or to the head's parameter | named refusals |
| a `break` taken by an inner `do … while (0)` | *changes on a list-loop iteration path that does not leave the loop* |

Tests: `every_near_miss_stays_refused`, `the_region_import_refuses_other_shapes`,
`a_break_out_of_an_inner_do_once_does_not_leave_the_loop`.

## 4. The pinned function at tip

`rule_92_reads_the_pinned_list_iteration_whole` reads
`sb_remove_chunk_from_segregated_backlog` whole and verbatim:

| Region path | Calls | Transition | Leaves |
|---|---|---|---|
| 0 | `mk_list_del`, `flb_log_check`, `flb_output_name`, `flb_log_print`, `sb_destroy_chunk` | `UnderflowClamp` | yes |
| 1 | `mk_list_del`, `flb_log_check`, `flb_output_name`, `flb_log_print` | `UnderflowClamp` | yes |
| 2 | `mk_list_del`, `flb_log_check`, `sb_destroy_chunk` | `UnderflowClamp` | yes |
| 3 | `mk_list_del`, `flb_log_check` | `UnderflowClamp` | yes |
| 4 | `mk_list_del`, `sb_destroy_chunk` | `Discharge` | yes |
| 5 | `mk_list_del` | `Discharge` | yes |
| 6 | none | none | no |

The outcomes are `[[], [UnderflowClamp], [Discharge]]`. The transitions are
r96's iteration statement's four `UnderflowClamp` and two `Discharge`, now
inside the loop. The match-then-break fixture reads the same. The base entry
still refuses the function (asserted in the same test).

## 5. Rule 92, amended in place

[Rule 92](../../agents/rules/92.md) states the region import, the
composition, the refusals and the "do not" list. No new rule id was needed,
so 108 is unused.

## 6. Lean (`QCore.LedgerLoop`, `AuditLedgerLoop.lean`)

* `admit_vectors`: `path_admitted` over the same rows as the Rust test
  `ledger_loop::tests::admit_vectors`. `continuing_is_inert`: an admitted
  continuing path carries nothing.
* `at_most_once`: over admitted region paths, every run of the loop (any
  number of continuing iterations, then at most one leaving one) carries at
  most one transition and at most one unlink. `pairing_composes`: pairing
  per iteration gives pairing for the loop. `no_break_breaks`: without the
  `break` the matching path is refused, and two matching iterations carry
  two transitions.
* `loop_effect`: with each transition a guarded saturating discharge
  (`QCore.BacklogLedger.satSub`), the loop's ledger effect is no change or
  exactly the leaving iteration's one discharge. `loop_does_not_wrap`: the
  loop never wraps the ledger.

There is no `sorry` and no project axiom. The audit prints only `propext`,
`Classical.choice` and `Quot.sound`.

## 7. Measurement

The run was taken from `git archive` trees of base `1c948fa14` and tip
`b7f08c6c2`, each with its own release `quirin-audit`, over this host's
`046accf6` preparation (`private/fb-046accf6`, read only). The scripts are in
[scripts/](scripts/), r96's with this worktree's paths: `run.sh`,
`opt-in-current.sh`, `system.sh`, `totals.py`, `moved.py` and
`changed_rows.py`. Each run went through `gate_slot.py audit`. Raw reports
are in this worktree's `private/m/`.

| Route | Base S/P/U/Unsafe | Tip S/P/U/Unsafe | Status moves | Rows with changed leaves |
|---|---|---|---|---|
| opt-in current (`--monkey-linked`) | 1,223 / 2 / 3,572 / 7 | 1,223 / 2 / 3,572 / 7 | 0 | 0 |
| fluent-bit-system | 124 / 0 / 320 / 4 | 124 / 0 / 320 / 4 | 0 | 0 |

The prediction (no move on any route) matched, so there is no Unknown->Safe
move to justify. Rule 92 has no product consumer, and every route T entry
other than rule 92's region import keeps the base refusal.

* Binaries (SHA-256): base `b669b5d2…116b`, tip `e7e69f58…25a6`.
* Reports (SHA-256):
  * opt-in: base `ec596099…56e3`, tip `97cc5cf9…7929`;
  * system: base `ec92d12e…dbd`, tip `c96140ad…609f42`.
* The byte digests differ only by run-specific fields. Row by row the
  reports are equal.
* Every build, checker install and run exited 0.

The pinned routes (`quirin-audit measure --declared`) cannot run on this
host. The tip binary answers *no subcommand `measure`* (exit 2): the measure
plugin is not on the plugin path, and the pinned inputs are absent. No
pinned figure is claimed.

## 8. Gate

`python3 scripts/gate_scope.py --base 1c948fa14 --out private/gate` was run
through `private/toolchain/env.sh` on `6b735c32c` (the records commit, with
the semantic tip's code). It **exited 1** on one step, which was already
failing at base:

* submodules 0, fmt 0, clippy 0 (`--all-targets -D warnings`);
* rust-suite 0: 728 units, 10,532 passed, 0 failed, 24 ignored;
* both reevaluation probes 0;
* Lean 0 (`check_lean_audits.py`, 548 audits);
* Python suite 1: 834 tests, 1 failure.

The failure is `test_build_matrix_sections`'
`test_each_derived_dimension_matches_the_section_it_counts`:
`dimensions.named_followups` is 1155 against 1154 entries. The committed
matrix at base `1c948fa14` already has exactly these counts, and this card
does not touch the matrix. So it is a base failure, left for the
integrator. Regenerating the matrix is the integrator's job.

Other checks:
* `check_report_hygiene.py` passes.
* The LLP64 fixture scan over the card's test paths exits 0 (0 counted, 2
  found: the pre-existing `cfg`-branched hits in `ledger_transition.rs`).
* `apply_amendments.py --check --profiles-base 1c948fa14` reports valid.

The provider gate was not run: no provider path changed. Logs are in this
worktree's `private/gate/`.

## 9. Hook points (likely conflicts)

* `crates/qcore-c-gateway/src/typed_source.rs`:
  * the `list_iteration` module declaration after `ordering`;
  * `import_with_getters`' record-field loop, moved verbatim into the new
    `selected_fields` helper (shared with the region import; the body is
    unchanged).
* `crates/qcore-c-gateway/src/lib.rs`: one `pub mod ledger_loop` line after
  `ledger_transition`.
* `crates/qcore-c-gateway/tests/unit/ledger_transition.rs`: one `mod
  loop_sites` declaration after `mod log_order`.
* Generated: `docs/agents/gateway.md`, `docs/agents/README.md`,
  `proof/QCore.lean`.
* The FB-MBL path-bound rerun works on route T's path enumeration
  (`MAX_PATHS`, `execute`). This card does not touch either. The region
  import calls `execute` and keeps T's bounds.

## 10. Increment paragraph

**FB-LEDGER-LOOP-SITES** (USER DECISION 2026-11-29: launch this card; gateway rule 92 amended, route T region import; Lean `QCore.LedgerLoop`; [report](../../reports/fb-ledger-loop-sites/README.md)). Rule 92 now reads a ledger update inside one safe list iteration. Route T gains a region import (`typed_source::list_iteration`) that only rule 92's `import_ledger_iteration` asks for; every other T entry keeps rule 11l's `loop for` back-edge refusal byte for byte. It recognises, on the typed AST, a `void` function of declarations without initialisers then one `for (C = (H)->next, N = C->next; C != (H); C = N, N = C->next)` as its last statement, whose body opens with rule 5l(2)'s `E = container_of(C)` binding. The rest of the body is read as one iteration region under `LEDGER_ADMISSION` and a control admission listing only `break`, with `E` as one more parameter. Each region path is marked as leaving the loop (its `break`) or continuing. Rule 92 (`ledger_loop::check_ledger_iteration`) checks every region path with its per-path reading, so pairing is per iteration. It also requires at most one transition and one unlink of the current element (`&E->F`) per path, and a transition or unlink only on a leaving path. So the loop changes the ledger at most once: its outcomes are no change or one leaving path's transition. Nothing is unrolled and no list length or termination is assumed. Kept refused: no `break`, a discharge outside the match, the list handed to a call, a store to a list node's links, any use of the cursors, two in one iteration, an unlink of another node, a nested loop, the plain and `prev` headers, statements before (with effects) or after the loop, `return`, `continue`, and a `break` taken by an inner `do … while (0)`. `sb_remove_chunk_from_segregated_backlog` (`sb.c:217-246`) now reads whole and verbatim from the pinned build's preprocessed text (`tests/fixtures/fb_046accf6/sb_remove_chunk.c`, re-derived byte for byte by `pinned_text.py`). It has six leaving paths (four `UnderflowClamp`, two `Discharge`, each with one `mk_list_del`) and one continuing path with neither. Lean: `at_most_once`, `pairing_composes`, `no_break_breaks`, `loop_effect`, `loop_does_not_wrap`, and `admit_vectors`, bound to the Rust table. Rule 92 has no product consumer, so nothing moved: opt-in current and system are identical at base `1c948fa14` and tip `b7f08c6c2`.

## 11. Follow-ups

* FB-LEDGER-LOOP-SITES: retired.
* No new follow-up. Rule 92 still has no product consumer (STATUS: "which no
  route reports yet").
