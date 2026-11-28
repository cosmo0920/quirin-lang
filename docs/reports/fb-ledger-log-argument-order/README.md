# FB-LEDGER-LOG-ARGUMENT-ORDER: rule 92 over the real log argument lists

Card FB-LEDGER-LOG-ARGUMENT-ORDER, 2026-11-28, the follow-up FB-BACKLOG-ACCOUNTING
(r82) registered. USER DECISION 2026-11-28: option A for FB-MBL-PINNED-BODIES,
this card first. Base `431700364` (main, r90). Commits: probe `7fc717851`,
prediction `cf9ba6ac7`, semantic `654ffa735` (the measured tip), records after.

## 1. Probe (base)

Route T, under rule 92's node admission, refuses every real log site with
*unsequenced call/read operands require an explicit ordering model*
(`ledger_log_order.rs`, `probe_route_t_refuses_every_real_log_site_at_base`):

| Site | Read as | Base |
|---|---|---|
| `flb_input_chunk.c:66-92` (logs `:70-72`, `:83-85`) | both helpers whole, `flb_warn` expanded | refused |
| `sb.c:262-290` (log `:278-282`) | `sb_append_chunk_to_segregated_backlog` whole | refused |
| `sb.c:228-238` (log `:229-233`) | the statement as its loop iteration (route T reads no list loop; FB-LEDGER-LOOP-SITES) | refused |
| `flb_input_chunk_protect`, `flb_input_chunk_set_limits` | whole and verbatim: FB-MBL-PINNED-BODIES' fixture `tests/fixtures/fb_046accf6/mem_buf_limit_bodies.c` (copied byte for byte from `b01503159`, SHA-256 `75c9e2c2…`, its `pinned_text.py` evidence) | refused |

## 2. The ordering reading (`typed_source_ordering.rs`)

C leaves a call's arguments unsequenced. Route T's base check refuses an
argument list with a call beside another read or call, since the call may
write what a sibling reads. The new reading changes that answer for one
case, and only for a consumer that asks (`import_source_functions_ordering_getters`;
rule 92's `import_ledger_functions` is the only caller). Every other T entry
passes an empty getter set and keeps the base refusal byte for byte.

* **Covered operands.** Side-effect-free reads, and calls to a getter whose
  read-only effect is **proved from its body**. The getter needs exactly one
  definition across the caller's unit and the units the consumer supplies,
  the caller's signature, and no variadic tail. Its body may use only
  `return`, `if` (no init statement, no condition variable), parameter
  references, integer and string literals, member and subscript reads, value
  casts, `?:` and non-assigning, non-dividing operators, with no `volatile`
  type anywhere (`prove_read_only`). The getter's own arguments must be
  call-free. Candidates are only callees that appear inside another call's
  argument list. No name list or contract proves anything.
* **Decision.** Every covered operand leaves memory unchanged, so each has
  the same value in every evaluation order, and T sequences them in AST
  order. Over kinds (`OperandKind`), `ordered_admits = base_admits ∨ no
  Opaque operand`.
* **Not touched.** The enclosing call (`flb_log_print`) and the getter call
  stay ordinary opaque `Call` operations on the path. Nothing is inlined or
  elided. Their effect rests on rule 92's existing premises (P-LEDGER-CALLEES,
  P-LEDGER-EXCLUSIVE) and, for the memory-buffer readings, P-MBL-NO-REENTRY.
  No new trusted premise is added. The card does not claim the log calls
  write nothing (FB-MBL-PINNED-BODIES' closure has 8 indirect calls).
* **Kept refused** (each pinned): a getter with no body anywhere, with two
  definitions, or with another signature. Also refused: a body that assigns,
  increments, compound-assigns, calls, declares a local or reads `volatile`;
  a getter whose argument is a call; another call beside the getter; and a
  getter call beside a read under an operator (the reading covers argument
  lists only).

The getter bodies are `flb_output.c:1321-1328` and `flb_input.c:1143-1150` at
`046accf6` (identical shape: `if (ins->alias) return ins->alias; return
ins->name;`). The tests supply each one in its own unit, as the real build
does, over the record cut to the two fields it reads.

## 3. Rule 92, amended in place

The rule text ([rule 92](../../agents/rules/92.md)) states the reading, its
kept refusals and its "do not" list. No new rule id was needed; 101 is
unused.

## 4. Pinned sites at tip (`ledger_log_order.rs`)

| Site | Tip |
|---|---|
| `flb_input_chunk_output_size_subtract` whole | `[UnderflowClamp, UnderflowClamp, Discharge]`, the literal-argument fixture's answer; calls per path `[flb_log_check, flb_output_name, flb_log_print]`, `[flb_log_check]`, `[]` |
| `input_chunk_output_size_add` whole | `[OverflowClamp, OverflowClamp, Charge]`, likewise |
| `sb_append` whole | `[OverflowClamp, OverflowClamp, Charge]`, paired with `mk_list_add` |
| `sb.c:228-238` iteration | four `UnderflowClamp`, two `Discharge`, paired with `mk_list_del`; the doubled-discharge mutation still refuses (not paired) |
| `flb_input_chunk_protect` whole, verbatim | 8 paths. Deduplicated, the rows are `protect_vectors` row for row. Two paths carry a log call, with `flb_input_name` before `flb_log_print` before `flb_input_pause` |
| `flb_input_chunk_set_limits` whole, verbatim | passes its log arguments; *callback path limit exceeded* (64; FB-MBL-PINNED-BODIES owns it). Without the getter body: the base refusal |

The base entry still refuses each helper (asserted in the same test).

## 5. Lean (`QCore.LogArgumentOrder`, `AuditLogArgumentOrder.lean`)

* `kind_vectors`: the decision over kind pairs and the two pinned argument
  shapes, the same table as the Rust test `operand_kind_vectors`.
* `ordered_extends_base`: the reading never refuses what the base admits.
  `ordered_new_only_read_only`: what it adds has no opaque operand.
* `readOnly_any_order`: read-only operands, evaluated in any index order,
  leave memory unchanged and give operand `i` its initial-memory value.
  `writer_breaks_order` (with `bump_not_readOnly`, `peek_readOnly`) shows
  one writing operand makes the order observable.
* `readOnlyBody_preserves` / `getter_readOnly`: the body reading's forms
  leave memory unchanged. `readOnlyBody_refuses`, `assign_writes` and
  `incr_writes` show the refused forms, which do write.
  `call_operand_readOnly`: a read-only argument plus a read-only body make a
  read-only operand.

There is no `sorry` and no project axiom.

## 6. Measurement

The run was taken from `git archive` trees of base `431700364` and tip
`654ffa735`, each with its own release `quirin-audit`, over this host's
`046accf6` preparation (`private/fb-046accf6`, read only). The scripts are in
[scripts/](scripts/): `run.sh`, `opt-in-current.sh` and `system.sh` (adapted
from FB-RETRY-OR6-ELEMENT-IDENTITY's), plus `totals.py`, `moved.py` and
`changed_rows.py`. Each run went through `gate_slot.py audit`. Raw reports are
in this worktree's `private/m/`.

| Route | Base S/P/U/Unsafe | Tip S/P/U/Unsafe | Status moves | Rows with changed leaves |
|---|---|---|---|---|
| opt-in current (`--monkey-linked`) | 1,221 / 2 / 3,574 / 7 | 1,221 / 2 / 3,574 / 7 | 0 | 0 |
| fluent-bit-system | 124 / 0 / 320 / 4 | 124 / 0 / 320 / 4 | 0 | 0 |

The prediction (no move on any route) matched: there is no Unknown->Safe
move to justify. Rule 92 has no product consumer, and every non-rule-92
route T entry keeps the base refusal.

* Binaries (SHA-256): base `0cdbeefe…b774`, tip `82d93ae4…ab8`.
* Reports (SHA-256):
  * opt-in: base `05dfe56b…c08c`, tip `1db031d4…d643`;
  * system: base `1309d2b5…cca8`, tip `4485f240…26c`.
* The byte digests differ only by run-specific fields; row by row the
  reports are equal.
* Every run exited 0.

The pinned routes (`quirin-audit measure --declared`) cannot run on this
host. The tip binary answers *no subcommand `measure`* (exit 2: the measure
plugin is not on the plugin path, and the pinned inputs are absent). No
pinned figure is claimed.

## 7. Gate

`python3 scripts/gate_scope.py --base 431700364 --out private/gate`
was run through `private/toolchain/env.sh` on tip `654ffa735` plus the
uncommitted report directory. It **exited 1** on one step: submodules 0,
fmt 0, clippy 0 (`--all-targets -D warnings`), rust-suite 0 (728 units,
10,478 passed, 0 failed, 24 ignored), both reevaluation probes 0, and Lean 0
(`check_lean_audits.py`, 542 audits). The Python suite exited 1 (834 tests,
1 failure). The failure was `test_report_hygiene`'s stale `docs/reports/INDEX.md`:
this card's new report directory was not yet indexed. That is this card's,
fixed by `build_docs_index.py`.

The Python suite was rerun with the gate's
`QUIRIN_CARD_GATE_BASE=431700364` once no audit of mine held a slot: **834
tests, OK** (1 skip), log `private/python-rerun3.log`.
* An earlier rerun without that variable failed
  `test_build_matrix_sections` only because the committed matrix still
  counts 541 Lean audits. That count belongs to the integrator.
* A rerun during this card's own system audit failed the load-sensitive
  `test_gate_slot_lane` (`short/1` != `short/0`), from slot contention;
  the quiet rerun passed.

Other checks:
* `check_report_hygiene.py` passes.
* The LLP64 fixture scan over the card's test paths exits 0 (0 counted, 2
  pre-existing `cfg`-branched hits in `ledger_transition.rs`).
* `apply_amendments.py --check --profiles-base 431700364` reports valid.

The provider gate was not run: no provider path changed. No base failure
was seen. Logs are in this worktree's `private/gate/`.

## 8. Hook points (likely conflicts)

* `crates/qcore-c-gateway/src/typed_source.rs`:
  * the `ordering` module declaration after `control`;
  * `import_source_functions_admitting_control`'s body, now delegating to
    `import_with_getters` (same body, plus one `getters` line before
    `derive`);
  * `derive`'s tuple parameter, which gains `getters`, set on the initial
    `Path`;
  * one `Path` field;
  * `Path::call`'s first line (`ordering::check_call_arguments` in place of
    `reject_unsequenced`).
* `crates/qcore-c-gateway/src/ledger_transition.rs`: the new
  `import_ledger_functions`.
* `crates/qcore-c-gateway/tests/unit/ledger_transition.rs`:
  * one `mod log_order` declaration;
  * `pub(super)` on six `mem_buf_limit` helpers;
  * one comment.
* Generated: `docs/agents/gateway.md`, `docs/agents/README.md`,
  `proof/QCore.lean`.
* FB-MBL-PINNED-BODIES' probe branch adds the same fixture file with
  identical bytes, so that add/add merges cleanly.

## 9. Increment paragraph

**FB-LEDGER-LOG-ARGUMENT-ORDER** (USER DECISION 2026-11-28: option A for FB-MBL-PINNED-BODIES, this card first; gateway rule 92 amended, route T; Lean `QCore.LogArgumentOrder`; [report](../../reports/fb-ledger-log-argument-order/README.md)). Route T gains an operand-ordering reading that only rule 92's import (`import_ledger_functions`) asks for: in one call's argument list, side-effect-free reads may sit beside calls to a getter proved read-only from its one body (found in the caller's unit or a unit the consumer supplies; same signature, non-variadic, built only from `return`, `if`, parameter references, literals, member and subscript reads, value casts, `?:` and non-assigning, non-dividing operators, no `volatile`; call-free arguments), so each operand's value is the same in every order and T sequences them in AST order. The enclosing call and the getter call stay opaque calls on the path; nothing is elided or inlined, and every other T entry keeps the base refusal byte for byte. With `flb_output_name`'s and `flb_input_name`'s bodies, rule 92 reads the pinned `flb_warn` sites whole (`flb_input_chunk.c:66-92`, `sb.c:262-290`, and `sb.c:228-238` as its loop iteration) with the literal-argument fixtures' transitions; `flb_input_chunk_protect` reads whole and verbatim (8 paths, `protect_vectors` row for row) and `flb_input_chunk_set_limits` passes its log arguments to the 64-path bound. Kept refused: a callee with no body, two bodies or another signature, a body that writes, increments, assigns, calls, declares or reads `volatile`, a getter with a call argument, an operator's operands. Lean: `kind_vectors` (bound to the Rust kind table), `readOnly_any_order`, `writer_breaks_order`, `readOnlyBody_preserves`, `call_operand_readOnly`. Rule 92 has no product consumer, so nothing moved: opt-in current and system identical at base `431700364` and tip `654ffa735`.

## 10. Follow-ups

* FB-LEDGER-LOG-ARGUMENT-ORDER: retired.
* FB-MBL-PINNED-BODIES: amended to point at this landing. What remains there
  is `set_limits`' path bound and `input_chunk_append_raw`.
* No new follow-up.
