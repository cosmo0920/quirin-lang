# W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH

Card for matrix follow-up W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH (registered by
W45-FB-BACKLOG-CIO-RETURN-CODES, whose amendments apply at r104 before this
card). USER DECISION 2026-11-29: "Measure first and write down the contracts
if available." Base `6940d59db` with the CIO card's tip `29aae3a63` merged in
(`3aa9315c1`, so the CIO declarations are in the base). Fluent Bit 046accf6
(`private/fb-046accf6`). This card changes qcore-provider-chunkio
declarations only. It adds no gateway rule, no vocabulary and no Lean.

## 1. Probe: the bodies

`lib/chunkio` is byte-identical at 046accf6 and 66910c10 (the CIO card's
`diff -r`). The `cio_log_*` macros (`cio_log.h:31-49`) are all
`cio_log_print(ctx, …)`. That function calls `cio->options.log_cb(ctx, level,
file, line, buf)` (`chunkio/logging.qv`). Every call below passes `ch->ctx`
as the context.

| Function | Reaches `cio_log_print` on |
|---|---|
| `_cio_file_up` (`cio_file.c:816-883`) | already mapped (:822), descriptor exists (:828), open fails (:848), `mmap_file` returns `CIO_ERROR` (:865). Inside `mmap_file` (`:345-490`): the resize arms (:408 error, :414 debug), the map failure (:424), the truncated read-only map (:431), the bad content size (:454), the format check (:476, and `cio_file_format_check` :205-282), and **the success exit** (`cio_log_debug`, :487) |
| `cio_chunk_up_force` (`cio_chunk.c:590-605`) | `cio_file_up_force` = `_cio_file_up(ch, CIO_FALSE)` (`cio_file.c:901-904`), for `CIO_STORE_FS` |
| `cio_chunk_down` (`cio_chunk.c:556-571`) | `cio_file_down` (`cio_file.c:920-958`): not mapped (:928). `munmap_file` (`:300-339`) runs `cio_file_sync` when unsynced and logs its failure (:320) |
| `cio_chunk_lock` (`cio_chunk.c:384-399`) | when up, `cio_chunk_sync` = `cio_file_sync` (`cio_file.c:1147-1250`): resize failure (:1217), success exit (:1246) |

The `cio_errno()` and `*_report_os_error()` arms print through
`cio_errno_print` (declared, `fprintf(stderr, …)`, no callback). None of the
four reaches another callback. No path frees, stores or hands on `ch` or
`ch->backend`, so the custody readings of NEIGHBOURS,
W45-CALLEE-CASCADE-RESIDUAL and the CIO card stand. The W46 refusal therefore
applies. A borrowed-only declaration is not in the plain map only if it
carries another clause. As a plain declaration it is read as user-neutral and
callback-free in every unit that does not define the body.

## 2. Probe: withdrawal measured

On scratch commit `26e855256` (on `3aa9315c1`, never landed), the three
declarations and their pins were removed. That commit also removed sb.c's two
`#link chunkio::cio_chunk_{down,up_force}` lines; `providers/contracts.py
sync` refuses a link to an absent declaration (`QL007`). Measured against
`3aa9315c1`, each side from its own `git archive` tree and release binary
([scripts/run.sh](scripts/run.sh); rows in
[rows/](rows/), written by [scripts/changed.py](scripts/changed.py)):

* **System route** 124 / 0 / 320 / 4 → 118 / 0 / 326 / 4. There are six
  `Safe -> Unknown` moves, one per variant (static and shared) of:
  * `flb_input_chunk.c::flb_input_chunk_down` (:20034);
  * `flb_input_chunk.c::flb_input_chunk_set_up_down` (:20019);
  * `flb_storage.c::flb_storage_chunk_restore_state` (:18935, in a branch
    condition);
  each gaining `call to uncontracted function `cio_chunk_down``. Leaves
  change, with no move, in `flb_input_chunk_create`, `flb_input_chunk_destroy`,
  `get_input_chunk_record_count`, `input_chunk_append_raw`, `input_chunk_get`
  and `flb_storage_quarantine_chunk` (both variants each), and in sb.c's
  `sb_segregate_chunks` and `cb_queue_chunks`. `flb_engine_start` reads
  `contract-pin-mismatch` for `sb_segregate_chunks`, because removing the
  `#link` lines changed that pinned text. That is an artifact of the
  withdrawal, not a cost of it.
* **Opt-in current** 1,223 / 2 / 3,572 / 7 → 1,217 / 2 / 3,578 / 7. There are
  six `Safe -> Unknown` moves: `cio_file.c::cio_file_up` and
  `cio_file.c::cio_file_up_force` (each calls `_cio_file_up`), and
  `flb_input_chunk_down` and `flb_input_chunk_set_up_down` (two variants
  each). `flb_storage.c` is not in this selection.

## 3. The contract that states the truth

The vocabulary exists. `resource_callback_member_invoked(OBJ, TAG.FIELD, A…)`
(C04.19.3, rule 12n) states a callback held in a record member and invoked
during the call. `cio_log_print` already states this same member
(LOG-PRINT-BODY-CONTRACTS). The other candidates do not fit:

* Rule 13u's callback premise (LIBC-CALLBACK-DECLARATIONS' amendment of rule
  10j) is for a `fnptr` parameter, and none of these functions has one.
* The C15 callee effects (`libc/callee_effects.qv`) are task/defer effects of
  libc callees.
* No other provider carries a `log_cb` premise besides
  `cmetrics/logging.qv`'s member invocation and librdkafka's
  `rk_plugin_callback_closure` ones.

The four declarations in `chunkio/chunk_residency.qv` now read:

```qcore
ensures normal resource_borrowed(ch);
ensures normal resource_callback_member_invoked(ch, cio_options.log_cb, _, _, _, _, _);
ensures normal resource_return_none();
```

(`_cio_file_up` also has `resource_borrowed(enforced)`). `cio_chunk_lock` is
newly declared. Its premise is `P-CG22-MEMBER-CLOSED-WORLD`, and it is
checked:

* A consumer decides the invocation only over the run's closed set of stores
  into `cio_options.log_cb` (the pre-pass). The run fold demotes a Safe or
  Pending row resting on the declaration when the run's set is not closed.
* Every candidate must be the identity at every `_` position. Otherwise the
  call refuses as `callback-member-open`, `callback-uncontracted` or
  `callback-effectful`.
* A declaration carrying a callback clause is not in the plain function map,
  so `legacy_counted_users::call_effect` reads it as having no contract in
  force (opaque), never as user-neutral.

That is the checked callback effect the W46 entries ask for. It admits
nothing they refuse. At 046accf6 the set is open
(`cio_set_log_callback(struct cio_ctx *, void (*log_cb))` stores a `void *`
formal; MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL), so every call of the four
is refused there.

**One reading recorded.** C04.19.3 describes `OBJ` as the parameter in which
the member lies. Here the member lies behind a pointer hop from `ch`
(`ch->ctx->options.log_cb`), the same way `cio_log_print`'s `void *ctx`
reaches it through an embedded record. The consumer keys the decision on
`TAG.FIELD` alone, over the whole run. `OBJ` contributes only its borrowed
custody, plus the constructed-state deferral of OP-CONSTRUCTOR-DECLARATIONS.
That deferral applies only to an object whose constructor states this very
member key, which no chunk constructor does, so it falls back to the refusal.
The reading therefore decides nothing a closer `OBJ` would not.

**Pins.** `quirin-audit pin` at 046accf6 ([scripts/pin.sh](scripts/pin.sh),
logs `private/pin/`):

| Step | Exit |
|---|---|
| pin | 0 (three re-pinned with their earlier identities voided, `cio_chunk_lock` new) |
| `--check` at 046accf6 | 0 |
| `--verify-contracts` | 0 |
| `--check --revision 66910c10` | 1, by design |

The 66910c10 check reports each entry "in force through the identity reviewed
at 046accf6; 66910c10 not recorded". This matches the CIO card. `_cio_file_up`
had a 66910c10 identity, and the text change voided it.

`providers/contracts.py sync` exits 0 after the pin. In the same commit:

* `contract-inventory.lock`: chunk_residency 6 → 7 declarations, 21 → 28
  clauses, and the four now in the `retaining` table;
* the `contracts.json` digest;
* `contract-load-path.json` (the sb.c link digests).

## 4. Tests

All tests are in `crates/qcore-c-gateway/tests/neighbours.rs`, an existing
target:

* `the_four_log_reaching_calls_state_the_callback`: each of the four is a
  retaining declaration, borrowed at every formal, with exactly one member
  invocation of `cio_options.log_cb`. `cio_chunk_is_up` stays plain.
* `the_log_callback_decides_only_over_a_closed_identity_set`, for each of the
  four:
  * a closed run set of an identity candidate gives Safe;
  * a closed empty run set gives Safe;
  * with no run facts the call is refused (`callback-member-open`);
  * with the `void *` setter shape (Fluent Bit's) it is refused
    (`callback-member-open`);
  * a releasing candidate is refused (`callback-effectful`);
  * a candidate with no contract is refused;
  * the replaced borrowed-only reading decided the open case Safe (for the
    three that had it).
* **Deliberately re-pinned.** NEIGHBOURS' headline
  `the_constructor_keeps_exactly_one_refusal_under_production_declarations`
  now pins exactly two refusals on `flb_input_chunk_create`. They are the
  open-member refusals at `cio_chunk_up_force` (:214) and `cio_chunk_down`
  (:259). The chained-tail halves, and `withdrawing_the_chained_tail_actual_…`,
  run under a derived borrowed-only control (`neutral_residency`, asserted to
  apply), so they still isolate the admission they were written for.
  `the_modules_under_test_are_the_production_ones` reads the two as retaining
  declarations.
* The CIO card's two tests lose their "lock stays undeclared" halves (renamed
  `the_card_declares_two_neutral_readers` and
  `the_error_and_size_reads_are_decided`). The sb.c fixture's only remaining
  refusal is `cio_chunk_up_force`'s open member.

The LLP64 scan exits 0 (`0 counted, 0 found`; the fixtures are inline and
spell no `long`).

## 5. Measurement

Base `6940d59db` (and the merged base `3aa9315c1`) against tip `4d544c291`.
Each side ran from its own `git archive` tree and release binary. Both routes
were admitted through `scripts/gate_slot.py`. The tip tree was archived from
`git stash create` object `6936a3f0c`, which is identical to `4d544c291` in
`providers/`, `contract/` and every crate source; only `tests/neighbours.rs`
differs, by `cargo fmt`. Totals and SHA-256 digests are in
[measurement.json](measurement.json), and every changed row is in [rows/](rows/).
`quirin-audit measure --declared` cannot run on this host (no pinned inputs),
so it was not run, and nothing is fabricated.

**System route.** 124 / 0 / 320 / 4 → 118 / 0 / 326 / 4. The six moves are
exactly the withdrawal's and the predicted ones:

* `flb_input_chunk_down`, ×2;
* `flb_input_chunk_set_up_down`, ×2;
* `flb_storage_chunk_restore_state`, ×2.

All six are `Safe -> Unknown`. The prediction block matches.

**Opt-in current.** 1,223 / 2 / 3,572 / 7 → 1,217 / 2 / 3,578 / 7. The six
moves are the withdrawal's: `cio_file_up`, `cio_file_up_force`,
`flb_input_chunk_down` ×2 and `flb_input_chunk_set_up_down` ×2. Base → tip
also shows the CIO card's `flb_input_chunk_get_real_size` leaf. No ChunkIO
home row of the four declarations moves.

No row moves Unknown → Safe on either route, so none needs justifying.

**Leaves against the prediction.** The status moves match, but the leaf text
differs in part from the prediction:

* `callback-member-open` appears where the actual is a plain name: the
  `flb_input_chunk_create` calls, sb.c's calls, `cio_file_content_copy`, and
  `cio_file_up`/`cio_file_up_force` on `_cio_file_up`.
* Where the actual is a member path (`ic->chunk`), the row reads `indirect
  memory access is outside the resource projection` instead. This happens in
  `flb_input_chunk_down`, `flb_input_chunk_set_up_down`,
  `flb_input_chunk_destroy`, `get_input_chunk_record_count`,
  `input_chunk_append_raw`, `input_chunk_get` and `flb_input_chunk_flush`'s
  `cio_chunk_lock`.
* In branch conditions it reads `unmodeled call, aggregate or indirect access
  in branch condition` (`flb_storage_chunk_restore_state`,
  `flb_storage_quarantine_chunk`).

All of these refuse, which is the fail-closed direction. The member-path
leaf means that closing the member set would not by itself decide those rows
(follow-up below).

`cio_chunk_lock`'s three callers trade `call to uncontracted function` for
the open-member refusal (`sb_segregate_chunks` :480) or the member-path
refusal (`flb_input_chunk_flush`, `input_chunk_append_raw`). None of them
moves status.

Raw outputs are in `private/m/run-{base,merged,withdrawn,tip}/{system,optin}/`
and the scratch trees in `private/m/trees/`.

## 6. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 6940d59db
--out private/gate` ran at head `4d544c291`. Later commits touch only this
report. Overall exit 0, with 17 steps passed:

| Step | Result |
|---|---|
| submodules, fmt, Clippy (workspace and three crates), both probes | 0 |
| Rust suite | 0: 278 units, 3,501 passed, 0 failed, 9 ignored |
| Python suite | 0: 834 tests |
| provider package build, verify-all, verify libevent | 0 |
| provider tests | 0: 188 passed, 1 ignored |
| provider fmt, provider Clippy | 0 |
| Lean | none selected; `check_lean_audits.py` run separately exits 0, 551 audits |

Logs are in `private/gate/` and `private/logs/`. Also run:

* `check_report_hygiene.py`;
* `apply_amendments.py --check --profiles-base 6940d59db`, in a scratch copy
  with the CIO card's amendments applied first, since this card retires an
  entry they register;
* `gen_rule_docs.py` and `gen_lean_roots.py` (no change).

## Increment paragraph

The paragraph is in [integration-amendments.json](integration-amendments.json)
(`increment_paragraph`). The integrator prepends it.

## Follow-ups

* Retires W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH. Amends
  W46-FLUENT-METADATA-CALLBACK-EFFECT and
  W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT.
* Registers W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS: at a declaration
  carrying a member invocation, a member-path actual (`ic->chunk`) is refused
  as an indirect access before the invocation is decided. So these rows would
  stay Unknown even with a closed member set.
* Still open, unchanged: MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL (the open
  `cio_options.log_cb` set), the three static `log_cb` candidates' own
  contracts, and W45-FB-BACKLOG-CIO-RESIDENCY-STATE.
