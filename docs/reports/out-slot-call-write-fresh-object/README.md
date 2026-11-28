# OUT-SLOT-CALL-WRITE-FRESH-OBJECT: a released clean fresh local keeps a bound out slot

Card OUT-SLOT-CALL-WRITE-FRESH-OBJECT (USER DECISION 2026-11-28, "launch
OUT-SLOT-CALL-WRITE-FRESH-OBJECT"). Base `431700364` (main, r90). Commits:
probe pins `51d63bcb9`, [PREDICTION.md](PREDICTION.md) `47ae9cc9d`, semantic
`7ddadca3c`.

It amends gateway rule [11r](../../agents/gateway.md#constraint-11r) in place
with (9) and adds Lean `QCore.OutSlotCallWriteFresh` (15 audited theorems).
No provider contract changes.

**Outcome.**

* **Rule 11r(9).** At a call whose actual is the value of a **clean** local,
  that position does not reach caller memory when the call's own contract
  releases it. Clean is proved from the frame's own flow (section 2).
  Every other position keeps 11r(8)'s reading byte for byte.
* **The fixtures.** Five shapes move from refused to `Safe`; every near miss
  keeps its base outcome (section 3).
* **The two named rows stay `Unknown`.** `rko` comes from
  `rd_kafka_op_req2(rkcg->rkcg_ops, …)`, whose actual is caller-reachable,
  and its pointer member is read into the slot. A premise taken from
  `rd_kafka_op_destroy`'s contract instead needs a decision that fail-closed
  does not settle (section 4).
* **Measured: nothing moved.** The opt-in route, base against the semantic
  tip, gives the same 1,221 / 2 / 3,574 / 7, no row moved and no leaf
  changed, as predicted (section 5).

## 1. Probes at base

**Fixtures** (`fresh_object` in
[`tests/out_slot_call_write_aliasing.rs`](../../../crates/qcore-c-gateway/tests/out_slot_call_write_aliasing.rs),
pinned at base in `51d63bcb9`). Every shape is refused at base. A fresh owned
object released after `*buf = data` poisons the slot like every near miss:
the callee reads `store through `*buf` without an out-parameter contract`
plus `unknown_alias:o`, and its testing caller reads `call to uncontracted
function `r``. The release before the slot store is `Safe`
(`a_release_before_the_slot_store_is_unchanged`).

**Current route** (opt-in `current --monkey-linked`, section 5): both rows are
`Unknown` at base with the leaves r89 recorded
([evidence/named-rows-base.txt](evidence/named-rows-base.txt)): unresolved
`rkcg`, `rko` and the slot, three indirect accesses, and rule 74l's refusal of
the second store (`owned result of resource API
`rd_kafka_topic_partition_list_new` stored through `*partitions` without an
out-parameter contract`). On this route neither row has a sanctioned out
slot, so 11r(8)'s poisoning is not what their leaves show: it would apply only
once a summary sanctioned the slot. Their only compiled caller,
`rd_kafka_share_subscription`, forwards its slot.

**The destroyer's real contract** (`rdkafka_op.c:345-628`, provider
`client.qv` `rd_kafka_op_destroy`):

* it calls `rko->rko_op_cb(rko->rko_rk, NULL, rko)` when the op is a callback
  op;
* it releases the members of the type's union arm (`rd_free`, list and
  partition-list destroyers, reference drops);
* it drops `rko_rktp` (whose final destroy may log through an rk_conf
  callback), `rko_error` and the reply queue, then `rd_free(rko)`.

For the rows' op (`rd_kafka_op_new(type)` in `rd_kafka_op_req2`, replied by
the cgrp handler, `rdkafka_cgrp.c:7519-7541`, and `rd_kafka_op_reply`,
`rdkafka_op.c:804-816`), `rko_op_cb`, `rko_rktp` and `rko_error` are null and
`rd_kafka_replyq_enq` (`rdkafka_queue.h:809-839`) clears the reply queue, so
the destroy frees only the op and the moved-out (now null) member. That is a
whole-program fact about members set by `rd_kafka_op_new`, the other
thread's handler and `rd_kafka_op_reply`. No contract states it today, and
the frame's own flow cannot prove it.

## 2. The rule

**Clean** (`legacy_out_slot_fresh_object.rs`, `Source`, `Mention`, `clean`):

* an automatic pointer local, not `static`, `extern` or a formal;
* initialised, and assigned only in statement position, from a null pointer
  constant or a direct call of a **fresh constructor**: a callee whose every
  lowered call in the analysis states `resource_return_owned` of heap kind
  (C04.1; a reference-kind, `Removed`, `Reallocated`, derived or non-owning
  result is not one), every actual of that call carrying no address;
* every other mention is a null test, a scalar `->` member read, a member
  store of a value carrying no address, or an actual of a directly named
  call with a `void` or scalar result whose other actuals carry no address.

**Carries no address**: an integer, floating or enumeration value, a function
pointer, a null pointer constant, a string literal, or the address or decay
of 11r(8)'s pointer-free frame object. A pointer to `const` is **not**
exempt: 11r(8) spares it as a write frame, but a callee may read a caller
pointer through it and store it into the object.

**The spare** (`Frame::writes`): a clean local at a position that every
matching applied call releases (`Released`, `Consumed`).

**Premise stated, not proved.** 11r(8)'s frame, extended to a constructor's
result: a callee reaches caller memory only through what its actuals
designate and what is reachable from there. So a constructor handed no
address stores none into its fresh result, and that result is distinct from
every object live at entry. File-scope reach stays
OUT-SLOT-CALL-GLOBAL-REACH's.

**Why the list, and not less.** `QCore.OutSlotCallWriteFresh` proves that
under the premise a clean object's reach bit stays clear
(`a_clean_object_reaches_nothing`), and that each unlisted mention can set it
(`an_unlisted_mention_can_reach`). The transfer is sound
(`transfer_sound`) and agrees with 11r(8) on every call with no candidate
local (`agrees_with_eleven_r_eight`, `transfer_agrees`).

**Hook points** (shared files):

* `legacy_out_slot_call_write.rs`: the `fresh_object` submodule, `Call.fresh`,
  `Applied.released_positions`, the spare in `Frame::writes`, and
  `frame()`'s new `instructions` argument;
* `legacy_transfer.rs`: the one `out_slot_call_write::frame(…)` call passes
  `cfg.nodes`' instructions.

## 3. Fixtures and Lean

`fresh_object` (17 tests). Each asserts both functions' status, complete
diagnostics and carried premises.

* **Now `Safe`** (callee and caller): a fresh object released after the slot;
  with scalar and null member stores and a scalar member read; released under
  `if (o)`; assigned after a null initialiser; used by a clean call before the
  slot store.
* **Unchanged**: the release before the slot store (`Safe`); an object from a
  non-owning result, a file-scope object, a formal; a member stored from the
  formal, the slot or a global; `x_obj_attach(o, name)`; a second reaching
  actual of the release; `x_obj_fill(o, name)` with a `const char *` source; a
  non-releasing call after the slot; an uncontracted callee; a constructor
  handed the formal (the rows' shape); a copy; the address taken; the
  move-out shape. The r89 pin `a_slot_bound_before_the_destroy_stays_refused`
  (`op_constructor_declarations.rs`) passes unchanged: its constructor is
  clean, but `*out = rko->payload` reads a pointer member.

`QCore.OutSlotCallWriteFresh`: `freshVectors` is the Rust `FRESH_VECTORS`
(unit test `the_fresh_vectors_hold`), one vector per fixture that reaches the
reading (`fresh_vectors_hold`, `fresh_vectors_transfer`). There are no
placeholders and no project axioms.

## 4. Stop: a premise from the destroyer's contract

The rows need a premise the frame cannot prove: that `rd_kafka_op_destroy`,
for this op, reaches no caller memory through `rko`. Fail-closed does not
choose among these:

* **(A) Keep the refusal.** The rows stay `Unknown` at 11r(8). Nothing is
  stated.
* **(B) A result-state statement on `rd_kafka_op_req2` plus a frame clause on
  the destroyer.** `rd_kafka_op_req2` would state that its reply's
  `rko_op_cb`, `rko_rktp` and `rko_error` are null and its reply queue
  cleared (new member-null vocabulary beside `resource_member_owned`).
  `rd_kafka_op_destroy` would state that, with those members null, it writes
  only `rko` and the objects its decided arm owns. Then 11r(9) would read the
  op as clean at the destroy despite the reaching constructor actual. This is
  a new declared assumption carried on every dependent verdict, and a
  provider sync.
* **(C) Extend the frame reading to the move-out.** Admit the pointer
  member read stored straight into the slot and nulled by the next
  statement. This alone does not move the rows, whose constructor actual
  reaches, so it only matters together with (B).

Recommended: **(A)** for now, with (B) as the implementable next card when
the rows are pursued together with OUT-SLOT-REWRITE-AFTER-OWN-TEST and their
indirect accesses. Alone, (B) moves nothing: the rows are blocked anyway by
their `!*out && !err` re-store and the indirect accesses (section 6), and it
adds a whole-program declared assumption for two rows with no compiled caller
that passes a known-null slot. The source reading in section 1 supports
(B)'s statement for these ops, so it would be sound as a declared assumption.

## 5. Measurement

Opt-in `current --monkey-linked` over the prepared Fluent Bit `046accf6`
inputs (`private/fb-046accf6`, read-only), `--jobs 12`. Each revision ran from
its own `git archive` tree with its own release `quirin-audit`
([evidence/scripts/](evidence/scripts/): `run.sh` and `opt-in-current.sh`,
`fb-retry-or6-element-identity`'s with the worktree and the archived
`opt_in_providers.py` paths changed; `named_rows.py` lists the rows). Raw
outputs are in the worktree's `private/m/run-{base,tip}/` (not committed).

| run | binary sha256 | started / finished (UTC) | exit |
|---|---|---|---:|
| base `431700364` | `ebc8d577c1ad2f05…4aefc483a10` | 2026-11-28 11:27:05 / 12:38:06 | 0 |
| tip `7ddadca3c` | `8a1caa27886cd985…e890b2fcf3` | 11:41:05 / 12:48:57 | 0 |

Raw report digests: base
`68b9bfbbd58332f9672b896d18fdf751553895c815320cd043b4124ce51bbb3d`, tip
`b01d14407720bbf24e1c53376bb31224e0fc7ec30d8a6c2a22eb91bd5cb9c992`.

* Totals ([totals-base.json](evidence/totals-base.json),
  [totals-tip.json](evidence/totals-tip.json)): both 1,221 Safe / 2 Pending /
  3,574 Unknown / 7 Unsafe, 2,091 access rows, 202 alone, 8,911 leaves.
* [moved-rows-base-tip.jsonl](evidence/moved-rows-base-tip.jsonl) is
  `{"moves": {}}`; [changed-rows-base-tip.txt](evidence/changed-rows-base-tip.txt)
  is empty: no row changes status or any leaf. No Unknown -> Safe move to
  justify.
* [named-rows-tip.txt](evidence/named-rows-tip.txt) equals the base listing
  byte for byte.

Against the prediction (`none` on every route): held. The system slice does
not contain the rows (as r89 recorded), so it was not run. Pinned routes
(`quirin-audit measure --declared`) cannot run on this host (no
`build/cycle19` inputs or baselines); nothing is claimed for them.

## 6. The other blockers on the rows

Each still blocks both rows on its own; none is discharged here.

* **`!*out && !err`.** After the destroy the body re-reads the slot and, when
  it is null and `err` is zero, stores `rd_kafka_topic_partition_list_new(0)`
  through it. Rule 74l refuses that second store (its leaf above); a summary
  for the row would need the keep-or-deliver reading of a slot the body
  itself first wrote, then tested together with a scalar. That is a summary
  shape, not a call-write question, and is registered as
  `OUT-SLOT-REWRITE-AFTER-OWN-TEST`.
* **The indirect accesses.** `rkcg->rkcg_ops` reads a member of
  `rd_kafka_cgrp_get(rk)`'s untracked result, and `rko->rko_err` and the
  member move read members of the op; they are rows of the existing
  CG10-INDIRECT-ACCESS-SOLE-RESIDUALS census and of rule 96's move-out
  (whose stated case needs the req2 result's state, which the unresolved
  `rkcg` actual keeps from applying, as r89 recorded). Nothing small and
  sound discharges them here.

## 7. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 431700364
--out private/gate-1` (full mode: the diff reaches `qcore-c-gateway`; Lean
all, a proof root changed; no provider gate), at the semantic tip `7ddadca3c`
with the report in the working tree. Record: [gate/gate-1.json](gate/gate-1.json).

* gate-1: **exit 1**, one Python failure. submodules 0; fmt 0; Clippy 0; the
  Rust suite 0 (728 units, 10,489 passed, 0 failed, 24 ignored, 150 filtered);
  both reevaluation probes 0; Lean 0 (542 audits); Python 1 (834 tests, one
  failure: `test_real_repository_passes_hygiene_and_index_checks`, the stale
  `docs/reports/INDEX.md`, because the new report directory was not yet
  indexed). Fixed by `python3 scripts/build_docs_index.py` in the records
  commit.
* After the fix: `QUIRIN_CARD_GATE_BASE=431700364 python3 -m unittest discover
  -s scripts/tests` 0 (834 tests, 1 skipped); `python3 scripts/check_report_hygiene.py` 0;
  `python3 scripts/apply_amendments.py integration-amendments.json --check
  --profiles-base 431700364` 0; the LLP64 fixture scan over the changed test
  files 0 (0 counted).

No base failure was seen.

## Follow-ups

In [integration-amendments.json](integration-amendments.json):

* `OUT-SLOT-CALL-WRITE-FRESH-OBJECT` is **amended**, not retired: the
  frame-flow reading landed (11r(9)); the rows need option (B) or (C) of
  section 4, a decision.
* `OUT-SLOT-CALL-WRITE-FRESH-ACTUAL` is **amended**: its release half
  (`free(tmp)` on a clean fresh local) is discharged by 11r(9); a write into
  a fresh buffer that does not release it (`memcpy(data, src, n)`) still
  poisons.
* `OUT-SLOT-REWRITE-AFTER-OWN-TEST` is **registered** (section 6).
