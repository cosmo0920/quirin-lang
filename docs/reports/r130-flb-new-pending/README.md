# R130-FLB-NEW-PENDING: flb_output_new and flb_filter_new review-pending (stopped on parity)

Card of batch r130, base `9e1ef771a`. USER DECISION 2026-12-06 (1): declare
`flb_output_new` and `flb_filter_new` on the landed `flb_input_new` precedent,
**conditional on behaviour parity**. Parity failed, so the change is **not
landed**. The card branch carries the probe, the prediction and these records.
The withheld change is kept as local branch `r130-flb-new-pending-withheld`
(`f7bd1a709`) and as [run/withheld-change.diff](run/withheld-change.diff).

## Increment paragraph

**R130-FLB-NEW-PENDING** (USER DECISION 2026-12-06 (1), conditional on
behaviour parity; queue row #46's last two omissions; [report](README.md)).
The card wrote `quirin-provider-fluent-bit:fluent_bit/output_filter_instance.qv`
on the `flb_input_new` precedent. In both declarations `config` and `data`
are borrowed under `resource_review_pending(..., rewrite_before_acceptance)`,
because both are retained (rule 10j). The name argument and the scalar are
borrowed. The result is `resource_return_interior(config, nullable)`, also
held. Each declaration carries `quant #view_of fluent_bit/null_deref.qv`.
Parity failed on the standard `current` route at `046accf6`, over the nine
units that define or call the two functions (16 configurations). Two
functions of `src/flb_lib.c`, `flb_output` and `flb_filter`, move
**Unknown -> Pending** (`awaiting-human-review`) in both configurations. The
held call was their only open reason. The other 414 function rows and all 16
unit verdicts are identical. Only the unit reason texts change, in five
files: fewer unsupported operations and more held calls. Under the brief the
change is not landed. It is kept on local branch
`r130-flb-new-pending-withheld` for the user's decision. Queue row #46 keeps
both functions omitted.

## What the withheld change declares

Bodies read at `1a9b0d532` (both defined directly in `src/`). The full module
header, with every file:line citation and the NOT CLAIMED list, is in
[run/withheld-change.diff](run/withheld-change.diff).

| Function | `config` | name argument | `data` | scalar | result |
|---|---|---|---|---|---|
| `flb_output_new` (`src/flb_output.c:1221-1496`) | held borrow, `rewrite_before_acceptance`: kept as `instance->config` (`:1313`), linked into `config->outputs` (`:1485`), also kept by the instance's processor (`:1488`, `src/flb_processor.c:786`) | borrowed: compared by `check_protocol` and `flb_plugin_alias_get`, copied by `flb_net_host_set` (`src/flb_network.c:162-224`) | held borrow, `rewrite_before_acceptance`: `instance->data` (`:1365`) | `public_only` borrowed | held `resource_return_interior(config, nullable)` |
| `flb_filter_new` (`src/flb_filter.c:447-530`) | held borrow, `rewrite_before_acceptance`: `instance->config` (`:496`), linked into `config->filters` (`:528`) | borrowed: `strcasecmp`, `flb_plugin_alias_get` | held borrow, `rewrite_before_acceptance`: `instance->data` (`:519`) | none | held `resource_return_interior(config, nullable)` |

The failure arms of `flb_output_new` (the card asked about these). Every arm
after the allocation returns NULL and frees the instance and
`http_server_config`. No arm frees or unlinks anything `config` or `data`
owns. The arms release different member sets:

- **Proxy-context arm** (`:1347-1355`): leaves the `flb_callback_create`
  context (`:1331`) unreleased.
- **Singleplex arm** (`:1450-1455`): leaves the callback, the proxy context
  and the `flb_net_host_set` strings unreleased.
- **Throttle arm** (`:1474-1482`): leaves the proxy context and the host
  strings unreleased.
- **Host-set arm** (`:1423-1443`): releases the callback, the proxy context,
  `http_server_config` and the instance.

The result clause claims only three things: a non-NULL result is in
`config`'s list, it is released by `flb_output_exit` /
`flb_output_instance_destroy` (`:1084-1095`, `:951`), and every failure
returns NULL. It does **not** claim that the failure arms release what they
allocated. That clause is held as well.

Neither function calls a plugin callback. Neither is a macro or a static
inline. At the base neither is declared in resource v1: the only declarations
are the bounds models in `null_deref.qv:100,106`.

## Call sites

[run/probe-call-sites.txt](run/probe-call-sites.txt). At `1a9b0d532`:

- `flb_output_new`: 6 calls in 6 files.
- `flb_filter_new`: 5 calls in 5 files.

r129's 7/7 and 6/6 counted the definition as well. The call sites at
`046accf6` are listed per file in the probe.

## Prediction

[PREDICTION.md](PREDICTION.md) (`4d368c0f3`): `route system` / `none`, and
identical verdicts on the parity selection. **The parity half was wrong.** I
assumed every caller kept another non-hold reason. The two `src/flb_lib.c`
wrappers had none: their only diagnostic was the uncontracted call itself.
The system route itself was not run (see below).

## Behaviour parity

The standard `quirin-audit current` route
([scripts/run-current.sh](scripts/run-current.sh), under
`gate_slot.py audit`):

- **Source:** Fluent Bit `046accf6` (`private/fb-046accf6`, read only).
- **Selection:** [run/selection.json](run/selection.json), the 9 files that
  define or call either function.
- **Database:** all 16 configurations of those files, sha256 `e2e24a04…`
  ([scripts/make_db.py](scripts/make_db.py)).
- **Binaries:** one per side, each built from its own tree with
  `cargo build --release --locked -p qcore-audit`, because the binary embeds
  the provider contracts. The module is also read at run time through
  `providers/contract-load-path.json`.

| Run | Binary sha256 | Exit | Units (Safe / Pending / prov. Unsafe / Unknown) | Review holds |
|---|---|---|---|---|
| base `9e1ef771a` | `90727c25…` | 0 | 0 / 0 / 6 / 10 | 11 declarations, 14 markers; 10 functions, 32 call sites held |
| change (`f7bd1a709`'s tree before the live-revision pins) | see [run/change-console-summary.txt](run/change-console-summary.txt) | 0 | 0 / 0 / 6 / 10 | 13 declarations, 20 markers; 14 functions, 49 call sites held |

**Diff** ([run/parity-diff.json](run/parity-diff.json), from
[scripts/compare_current.py](scripts/compare_current.py), exit 1). There are
418 function rows across 16 unit rows:

| Unit | Function | Base | Change | Base reason | Change reason |
|---|---|---|---|---|---|
| `src/flb_lib.c` (both configurations) | `flb_output` | Unknown | **Pending** | `call to uncontracted function flb_output_new` (`:285`) | held: `flb_output_new` awaits human review (`must-be-rewritten-before-acceptance`) |
| `src/flb_lib.c` (both configurations) | `flb_filter` | Unknown | **Pending** | `call to uncontracted function flb_filter_new` (`:298`) | held: `flb_filter_new` awaits human review |

Every unit verdict is unchanged. Unit reason texts change in the
`flb_lib.c`, `flb_help.c` and `flb_chunk_trace.c` units (both configurations
each) and in `calyptia.c`: one or two unsupported operations become held
calls. The two definitions keep their verdicts: `flb_output_new` stays a
provisional Unsafe from its own body, and `flb_filter_new` stays Unknown.
In the same base run, `flb_input` in the same unit is already Pending through
the `flb_input_new` precedent. With the change, `flb_output` and `flb_filter`
would match it.

The change run predates pinning `flb_output_new` at `046accf6`, where it was
not in force (see the next section). The hold applied anyway, and
`flb_filter_new` was in force through the `1a9b0d532` identity. A run after
that pin cannot restore parity, so it was not made.

**Routes not run:**

- **Whole fluent-bit-system route:** stalls on this host (brief). Its only
  unit touching the functions is `src/flb_output.c`, which defines
  `flb_output_new`. That definition's row did not move in the selection run.
- **`measure --declared` (pinned corpus at `66910c10`):** cannot run here. If
  its selection includes `src/flb_lib.c`, the same two rows would be expected
  to move. This was not measured.
- **Root and provider tests that load the module** (`qcore_contract_corpus`,
  `contract_views`, the provider crate tests): not run, because the change is
  not landed. On the withheld tree, `contracts.py sync` exited 0 and synced
  `views` (77 multi-module functions, 81 relations).
- **`src/fluent-bit.c`:** a gateway Unknown on this route (`-fPIE` cannot be
  preserved), so its calls are never analysed.

## Pin and provider checks (withheld tree only)

- `contracts.py sync` (first): exit 1. It asked for the pin, as designed.
- `quirin-audit pin --source-root <1a9b0d532> --crate
  quirin-provider-fluent-bit`: exit 0. 416 pinned, 0 flexible;
  `+ flb_filter_new`, `+ flb_output_new`. `contracts.lock` gained 58 lines
  and lost none.
- `contracts.py sync` (second): exit 0.
- **Live revisions** (`pin --check`, read only; each exits 1;
  [run/live-revision-pin-check.txt](run/live-revision-pin-check.txt)):

  | Revision | Crate line | `flb_filter_new` | `flb_output_new` |
  |---|---|---|---|
  | `66910c10` | 119 recorded, 279 via another revision, 18 not in force, 0 stale | in force via the `1a9b0d532` identity | not in force (source changed) |
  | `046accf6` | 178 recorded, 221 via another revision, 17 not in force, 0 stale | in force via the `1a9b0d532` identity | not in force (source changed) |
  | `6d12f29c` | 31 recorded, 368 via another revision, 17 not in force, 0 stale | in force via the `1a9b0d532` identity | not in force (source changed) |

  I read the `flb_output_new` body at each revision
  ([run/live-revision-bodies.txt](run/live-revision-bodies.txt),
  [scripts/bodies.py](scripts/bodies.py)). Against `1a9b0d532` it differs in
  three ways:
  - scalar stores only (`ch_events`, `__EMSCRIPTEN__` arms, and
    `tls_crl_file` at `66910c10`);
  - the throttle initialisation and its failure arm are absent;
  - `flb_processor_create` and `flb_net_host_set` keep the same custody
    (`src/flb_processor.c:603,605`, `src/flb_network.c:215`).

  Custody is unchanged, so landing would add a `--function flb_output_new` pin
  at each revision. That step was not taken, because the change is withheld.

## Options for the user

1. **Accept the movement and land the withheld branch.** Then add the three
   live-revision `--function` pins and run the scoped gate. `flb_output` and
   `flb_filter` (`src/flb_lib.c`) become Pending under
   `must-be-rewritten-before-acceptance`, like `flb_input` today. Nothing
   becomes Safe or Unsafe.
2. **Keep both omitted** (the current state). The two functions wait for a
   retained-pointer mode in resource v1 (rule 10j).
3. **Add a retained-pointer vocabulary** first (a separate vocabulary card,
   with Lean parity). Declare both afterwards without holds on `config` and
   `data`.

Declaring only one of the two does not help: each moves its own wrapper.

## Files likely to conflict

On this branch: `docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md`
(row #46 only) and `docs/reports/INDEX.md`. If option 1 is taken, the
withheld branch also touches `providers/quirin-provider-fluent-bit/src/lib.rs`,
`cycle19-resource-contracts.json`, `providers/contract-load-path.json`,
`providers/contract-views.lock`, and the fluent-bit `contracts.lock` and
`contract-inventory.lock`, all shared with other provider cards.

## Follow-ups

- The user's decision among the options above.
- `flb_output_new`'s failure arms leak instance members (the callback
  context, the proxy context, the host strings) on three arms at `1a9b0d532`.
  This is a source observation, not a validated defect. It is recorded in the
  withheld module's header.

## Gate

| Command | Exit | Notes |
|---|---|---|
| `gate_slot.py build -- cargo build --release --locked -p qcore-audit` (base, change) | 0, 0 | logs `private/parity/build-{base,change}.log` |
| `quirin-audit current` parity selection (base, change) | 0, 0 | `private/parity/run-{base,change}/` |
| `compare_current.py` | 1 | 4 function rows moved (2 functions × 2 configurations) |
| `contracts.py sync` (withheld tree) | 1, then 0 | `private/parity/sync{1,2}.log` |
| `pin` at `1a9b0d532` (withheld tree) | 0 | `private/parity/pin-1a9b.log` |
| `pin --check` at `66910c10`, `046accf6`, `6d12f29c` | 1, 1, 1 | `private/parity/check-*.log` |
| `gate_scope.py --base 9e1ef771a` (records-only tip) | see the hand-back | `private/gate/` |
