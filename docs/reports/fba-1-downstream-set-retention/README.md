# FBA-1: withdraw the plain-borrow declaration of `flb_input_downstream_set`

Card FBA-1 of the follow-up implementation batch FB-A (user direction
2026-12-13, "Launch a card for the remaining named followups"). Base
`56f0bf31b`. Commits: semantic `dcb520ce3` (contract withdrawal and lock
resync), then these records. Discharges
`FLB-INPUT-DOWNSTREAM-SET-RETENTION`.

**Published property and scope.** Custody (`c.custody`) on the opt-in current
route, Fluent Bit `1a9b0d532`. Provider contract change only: no analyser,
rule, Lean or fixture change.

## Increment

**FBA-1 / FLB-INPUT-DOWNSTREAM-SET-RETENTION** (provider contracts only;
`fluent_bit/http_common_downstream.qv`). The landed declaration of
`flb_input_downstream_set(stream, ins)` (queue row 19, `5c6d3bc8d`) stated
`resource_borrowed(stream)`, but at Fluent Bit `1a9b0d532`
(`src/flb_input.c:3442-3460`) a threaded input links `&stream->base._head`
into `&ins->downstreams`: `ins` retains `stream` when
`flb_input_is_threaded(ins)` holds. Resource v1 cannot state that
retention, so the declaration is withdrawn and every caller fails closed on an
uncontracted call. Measured base against change on the current route over every
unit that defines or calls the function: 12 of 214 function rows change their
leaves, all at a `flb_input_downstream_set` call, no status moves (unit
verdicts 12 Unknown / 1 Unsafe and rows 43 Safe / 4 Pending / 166 Unknown /
1 Unsafe on both sides), no `Unknown -> Safe`.

## Can resource v1 state the retention?

No. Read against contract specification C04.14:

- **C04.14 (placement, withholding).** A retained pointer is never reduced to
  a plain `resource_borrowed`. The landed declaration did exactly that, so it
  was unsound, not only imprecise.
- **C04.14.1 (guarded retentions).** A `when X OP K` guard names an integer
  parameter `X` distinct from `P` and `H`. The retention here depends on
  `flb_input_is_threaded(ins)`, a predicate of the pointer `ins` (its
  `is_threaded` field). No integer parameter selects it, so no guard can state
  it.
- **C04.14.3 (holder paths).** `ins.downstreams` would be an admissible holder
  path, but holder paths take no `when` guard.
- **C04.4 item 3.** No custody mode may depend on another argument's runtime
  value, so the mode cannot switch between borrow and retention either.

An *unconditional* `resource_retained_by(stream, ins)` (or `ins.downstreams`)
over-approximates the body and would be sound. It was not adopted, because the
measurement shows it would gain nothing: every caller passes a member actual
(`ctx->downstream`, `ctx->http_server.downstream`, `session->downstream`) and a
formal or member holder (`ins`, `ctx->ins`, `input_instance`). Route G's table
(gateway rule 12t) refuses caller-supplied holders and unnameable actuals as
`retention-undecided`, and a retaining declaration is withheld from the
function map anyway, so each call site would stay Unknown with a different
reason. Withdrawal is the brief's prescribed outcome when the conditional
retention cannot be stated. Its stated reason is recorded in the module's
header comment.

## What changed, file by file

- `providers/quirin-provider-fluent-bit/contracts/fluent_bit/http_common_downstream.qv`:
  the `flb_input_downstream_set` declaration is removed. The audit comment now
  records it as a fail-closed omission, with the body citation and the C04.14
  and C04.14.1 reasons.
- `providers/quirin-provider-fluent-bit/contracts.lock`: the
  `flb_input_downstream_set` pin entry is removed (`providers/contracts.py
  sync`). The crate now has 718 pinned and 0 flexible declarations.
- `providers/quirin-provider-fluent-bit/contract-inventory.lock`: the module
  goes from 7 declarations / 34 clauses to 6 / 30, and its sha256 changes.
  The crate totals are 108 files, 746 declarations and 3,648 clauses.
- `contract-load-path.json` and `cycle19-resource-contracts.json`: unchanged.
  The module stays in the resource view. `sync` rewrote nothing else.
- `docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md`, row 19:
  one appended sentence recording the withdrawal (7 functions, now 6).
- This report, [run/selection.json](run/selection.json),
  [run/moved-rows.json](run/moved-rows.json),
  [scripts/run-current.sh](scripts/run-current.sh),
  [scripts/moved.py](scripts/moved.py) and `integration-amendments.json`.

Nothing changes under `crates/*/src` or `compiler/src`.

## Theorems, binding and controls

None added. The card changes no rule, so hard invariant 6 asks for no Lean
change. The existing behaviour (an uncontracted callee is `Unknown`; a
retaining declaration is withheld from the function map) is already bound by
rules 12t and 13e and their modules. The negative control is the measurement
itself: the twelve call sites now carry `call to uncontracted function
flb_input_downstream_set`. The crate's pinned inventory lock is the regression
pin: `qcore_contract_corpus.rs` reads it, and re-adding the declaration fails
the provider gate until a reviewed lock diff lands with it. No C fixture was
written, so the LLP64 scan has nothing to scan.

## Measurement

`quirin-audit current` ([scripts/run-current.sh](scripts/run-current.sh),
R131-INSTANCE-CONSTRUCTORS' pattern, under `gate_slot.py audit`) at Fluent Bit
`1a9b0d532`:

- **Selection:** [run/selection.json](run/selection.json) lists the definition
  unit `src/flb_input.c` and every caller unit: `src/http_server/flb_http_server.c`
  and eleven input plugins. `plugins/in_unix_socket/unix_socket.c` has no record
  in the production compile database (the plugin is not built), so it reports
  the gateway's `selected source has no compilation database record` Unknown
  on both sides.
- **Database:** the twelve built files' entries from
  `private/fb-1a9b0d532/fluent-bit-clang-production/compile_commands.json`
  (sha256 `8d598b8e...`).
- **Binary:** one release `quirin-audit` built from this worktree (sha256
  `0cba625c...`) ran on both sides. The analyser reads the provider contracts
  at run time from the tree it runs in, so the sides differ only in that tree:
  `private/measure/base-src` (a `git archive` of `56f0bf31b`) for the base, and
  this worktree at `dcb520ce3` for the change.

| Run | Exit | Units (Safe / Pending / Unsafe / Unknown) | Function rows (Safe / Pending / Unsafe / Unknown) |
|---|---|---|---|
| base | 0 | 0 / 0 / 1 / 12 | 43 / 4 / 1 / 166 |
| change | 0 | 0 / 0 / 1 / 12 | 43 / 4 / 1 / 166 |

**Diff** ([run/moved-rows.json](run/moved-rows.json), from
[scripts/moved.py](scripts/moved.py); report sha256 `a07eabf0...` base and
`e45767dd...` change). No unit or function status moved. Twelve function rows
change their leaves, every one at a `flb_input_downstream_set` call site:

| Function | Call site | Leaf change |
|---|---|---|
| `in_elasticsearch_bulk_init`, `in_fw_init`, `in_http_init`, `in_mqtt_init`, `prom_rw_init`, `in_splunk_init`, `in_syslog_init` | `in_elasticsearch.c:122`, `fw.c:711`, `http.c:97`, `mqtt.c:73`, `prom_rw.c:76`, `splunk.c:76`, `syslog.c:147` | `unresolved resource identity ctx` becomes `call to uncontracted function flb_input_downstream_set` |
| `in_fw_start_tcp_listener`, `in_tcp_start_listener`, `in_udp_start_listener` | `fw.c:450`, `tcp.c:91`, `udp.c:80` | adds `call to uncontracted function` |
| `in_opentelemetry_init` | `opentelemetry.c:140` | as the first group, plus two `interior-borrow-ended` leaves (`decode_max_size`, `logs_max_size`): an uncontracted call ends interior borrows of the caller's objects, conservatively |
| `flb_http_server_init_on_input` | `flb_http_server.c:1700-1702` | adds `call to uncontracted function` and `unresolved resource identity result` (the call's result is no longer typed by a contract) |

Ten unit reason strings change their counts by one or three, from the same
leaves (unsupported operations +1, unresolved aliases -1, or +1/+0). Every
moved row was already Unknown on the base for other reasons, which is why no
status moves. The prediction was "Unknown stays Unknown, leaves change at the
call sites only", and it held. Raw outputs are in `private/measure/run-{base,change}/`.

## What stays open

Nothing from this follow-up. A future declaration needs either a guard on a
pointer field (`when ins.is_threaded`) or a per-call evaluation of
`flb_input_is_threaded`. That would only matter once the callers' other
blockers (`ctx` member identities, the holders' lifetimes) are discharged.
The existing open item for flag-selected custody,
`FLB-OBJECT-FLAG-CUSTODY` (selection by a field of the argument), is the
nearest vocabulary item. No new follow-up is registered: it would gain no
verdict on the measured callers.

## Findings

- The previous session's earlier scoped gate (started before this session,
  output `private/gate`) was still queued when this session began. It was
  left to finish, and it is the gate recorded below. A second invocation by
  this session refused at once because the output directory existed. That
  was its only effect, and its stray console files were removed.
- Outside scope (observation only, not presented as an upstream defect): at
  `1a9b0d532`, `flb_downstream_setup` links `&stream->base._head` into
  `&config->downstreams` when `config` is non-NULL (`src/flb_downstream.c:321`),
  and
  `flb_input_downstream_set` then `mk_list_add`s the same node into
  `&ins->downstreams` for a threaded input. Whether that relinking is
  intended is a Fluent Bit question, and no verdict here depends on it.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/contracts.lock` and
`contract-inventory.lock` (both regenerated by `providers/contracts.py sync`),
and row 19 of `docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md`.

## Gate

All through `private/toolchain/env.sh` and `scripts/gate_slot.py`.

Scoped gate: `python3 scripts/gate_scope.py --base 56f0bf31b --out
private/gate` on `dcb520ce3` (no `--full`, no `--landing`). The
`gate_scope` process exited after the Rust suite and before its later steps,
so it wrote no `gate.json` and has no overall exit. **The reevaluation probes
(`reevaluation_probe`, `reevaluation_followup`) were not run** for that
reason. Per the integrator's instruction, the gate was not rerun: the full
landing gate on the merged FB-A tip covers the probes. Each step that ran:

| Step | Exit | Counts / log |
|---|---|---|
| submodules | 0 | `third_party/libevent` at `d82464a2`; `private/gate/submodules.log` |
| `cargo fmt` (root and providers) | 0 | `fmt.log`, `provider-fmt.log` |
| Clippy (root, per-crate, providers) | 0 | `clippy*.log`, `provider-clippy.log` |
| provider package build, verify, verify-all | 0 | 5 packages verified; `provider-package-*.log` |
| Python suite | 0 | 922 tests OK; `python.log` |
| Rust suite (`run_test_binaries.py`, rust-suite slot) | 0 | 295 units, 3,639 passed, 0 failed, 10 ignored; `rust-suite.log`, `rust-suite/summary.json` |
| reevaluation probes | not run | gate_scope exited before them |

Other commands:

| Command | Exit | Counts |
|---|---|---|
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 652 Lean audits (unchanged; no proof/ change) |
| `providers/contracts.py check` | 0 | fluent-bit 718 pinned, 0 flexible; inventory 108 files / 746 declarations / 3,648 clauses |
| `scripts/apply_amendments.py ... --check` | 0 | retires FLB-INPUT-DOWNSTREAM-SET-RETENTION |
| `scripts/check_report_hygiene.py` | 0 | pass (after `build_docs_index.py`) |
| measurement runs (base, change) | 0, 0 | see Measurement |

Windows-target Clippy and the LLP64 scan were not run: the card changes no
Rust and adds no C fixture.
