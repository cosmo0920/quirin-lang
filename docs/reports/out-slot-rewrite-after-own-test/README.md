# OUT-SLOT-REWRITE-AFTER-OWN-TEST: a slot written, tested with a scalar, then re-stored

Card OUT-SLOT-REWRITE-AFTER-OWN-TEST (USER DECISION 2026-12-01, "launch this
card"; on 2026-11-28 the user kept the `rd_kafka_op_destroy` refusal, (A) at
r93). Base `e1b96cd04` (main, r106); no other card merged. Commits: probe
pins `a1a48f009`, [PREDICTION.md](PREDICTION.md) `7d226da18`, semantic
`e271dc297`, hook move `c2719f08d` (section 6).

It amends gateway rule [74l](../../agents/gateway.md#constraint-74l) in place
and adds Lean `QCore.OutSlotRewriteAfterOwnTest` (9 audited theorems). No
provider contract changes; rule id 126 was not needed.

**Outcome.**

* **The reading.** Inside rule 85's validation builds, `if (!*out && !err)
  *out = make(); return err;` now reads the re-store's arm with the slot
  null, and each edge reaches its own copy of the `return`. A body whose
  every path ends with exactly one owned object or null in the slot
  publishes mode (b) (`null_only`); a re-store over a live owned object
  publishes nothing (section 2).
* **The fixtures.** Three exact shapes and the upstream order with the
  destroy first move from nothing published to mode (b): a known-null caller
  is `Safe`, dropping the delivery leaks, any other slot is refused by name.
  Every near miss still publishes nothing, and no callee row is accused
  (section 3).
* **The two named rows stay `Unknown`,** as the brief expected: the destroy
  refusal (A) and the indirect accesses hold them (section 4).
* **Measured: nothing moved,** as predicted, on the opt-in current and the
  fluent-bit-system routes (section 5).

## 1. Probes at base

**The rows** (opt-in current, base run of section 5): both `Unknown` with
the eight leaves r93 recorded
([evidence/named-rows-base.txt](evidence/named-rows-base.txt)): unresolved
`rkcg`, `rko` (twice) and the slot, three indirect accesses, and rule 74l's
refusal `owned result of resource API rd_kafka_topic_partition_list_new
stored through *partitions` / `*topics`. Their only compiled caller,
`rd_kafka_share_subscription`, forwards its slot.

**Census** (lexical, `.c` files of the prepared `046accf6` source): a null
test of `*NAME` joined by a top-level `&&`/`||` occurs 9 times. Only the two
named rows store an owned result through the slot after the test. The rest:

| site | why it is not the shape |
|---|---|
| `rdkafka_feature.c:334` `if (!*apisp && fallback)` | stores a static table pointer, no custody |
| `rdkafka_sasl_oauthbearer_oidc.c:311` `if (!*header \|\| !*payload)` | two stored-through slots (rule 85 takes one) and no re-store |
| `rdkafka_broker.c:1117`, `chronicle.c:857`, `rdkafka_performance.c:739`, `tests/runtime/filter_kubernetes.c:192` | test a string's first character |
| `nightfall_api.c:423` `if (!*is_sensitive && …)` | a boolean slot |

**Fixtures** (`REWRITE_FILLS`, `REWRITE_UPSTREAM` in
[`tests/op_constructor_declarations.rs`](../../../crates/qcore-c-gateway/tests/op_constructor_declarations.rs),
pinned at base in `a1a48f009`, run at base from the archived base tree):
none publishes a summary, so every caller keeps `call to uncontracted
function fill`. That includes the whole-condition `if (!*out)` with a
possibly-null first store: rule 85 reads the branch, but the one `return`
joins the first object with the fresh one (two sites, `Ambiguous`).

Two further base facts found while probing:

* **The join.** With `!*out && !err`, the edge where the slot is null and
  `err` non-zero meets the edge holding the first object at the `else`
  target, which leaves a possibly-null site there; W4's reader refuses it
  (rule 74l (1)). Nesting the `&&` and giving each edge its own `return`
  removes both joins.
* **One-line fixtures.** Rule 11r(8)'s frame locates calls by line, so in a
  one-line body every call-bearing node is read as the destroy and poisons
  the slot. The upstream fixture is therefore written one statement per
  line, as the r89 fixtures are.

## 2. The rule

Rule 74l's amendment (`legacy_out_slot_rewrite.rs`). It acts only while rule
85 validates a body's one slot `*NAME` (`with_slot`); every other build, the
reported run included, is byte-for-byte unchanged.

1. **The connective** (`Parser::slot_connective_plan`, asked by the `if`
   statement in `legacy_c.rs` just before `planned_condition`). An `if` whose call-free controlling expression has
   a top-level `&&`/`||` chain with an operand that is that slot's null test
   is lowered by rule 5h's condition CFG. Each leaf decides through the
   routes a whole condition uses, so the slot test is the branch on the
   slot's binding and a scalar test is `NoOp`. `A && B` evaluates `B` only
   on `A`'s true edge.
2. **The tail** (`split_tail`, hooked after the body's statements are parsed
   in `legacy_c.rs`). Such an `if`, or a whole-condition slot test, with no
   `else` and no cell test, directly followed by the body's final statement,
   a `return`, takes a copy of that `return` on each edge. `if (C) S; return
   E;` is `if (C) { S; return E; } else return E;` in C. A two-operand `&&`
   whose other operand is supported and call-free is nested first, so no two
   edges meet before an exit.

Rule 85's two runs then decide, unchanged. The null entry reads W4's `Out {
nullable }` when every path ends with one live owned object or null in the
slot. The first store overwrote the caller's object, so the owned entry
fails and mode (b) is published. A re-store over a live owned object leaks
it, the run is not fully `Safe`, and nothing is published; a borrowed or
released first value reads no mode. Nothing is accused: the callee's own row
keeps rule 74l (2)'s refusal and its callers keep the uncontracted call.

**Why mode (b) and not a full W4 `Out`.** The W4 route never runs inside a
validation build, and the rows' early returns leave the slot unwritten
anyway, which only mode (b) reads. A body that writes the slot on every path
could carry a full `Out`; no measured row needs it.

**Hook points** (shared files):

* `legacy_c.rs`: the module declaration; one match arm in the `if`
  statement's `condition_plan`, before `planned_condition`; one
  `split_tail` call after `parse_block` in the body build. The first
  semantic commit put the connective hook at the head of `planned_condition`
  in `legacy_condition_desugar.rs`; that file's digest is a pinned
  reading-site artifact (`reading_site_domain`,
  `libc_reading_site_evidence` failed on it in gate run 1), so `c2719f08d` moved
  the hook and the file is byte-identical to the base;
* `legacy_summary.rs`: `mod keep_or_deliver` made `pub(crate)` so the unit
  vectors run against rule 85's `mode`.

## 3. Fixtures and Lean

Section `OUT-SLOT-REWRITE-AFTER-OWN-TEST` of
`tests/op_constructor_declarations.rs`. `rewrite_reading` classifies what a
body's callers read: `null-only` (known-null caller `Safe`, dropped delivery
`Leak`, uninitialised slot refused as `call to fill, whose summary delivers
its slot or leaves it unwritten, with a slot actual not known null`) or
`none` (every caller `call to uncontracted function fill`).

| fixture | first store | test | base | tip |
|---|---|---|---|---|
| `nullable-slot-and-scalar` | `c_item_new` (possibly null) | `!*out && !err` | none | **null-only** |
| `nullable-slot-only` | `c_item_new` | `!*out` | none | **null-only** |
| `nonnull-slot-and-scalar` | `c_item_make` | `!*out && !err` | none | **null-only** |
| `nullable-nonnull-and-scalar` | `c_item_new` | `*out && !err` (re-store when non-null) | none | none |
| `nullable-other-and-scalar` | `c_item_new` | `!*other && !err` | none | none |
| `nonnull-scalar-only` | `c_item_make` | `!err` | none | none |
| `borrowed-slot-and-scalar` | `h->payload` (borrowed) | `!*out && !err` | none | none |
| `released-slot-and-scalar` | `c_item_new`, then `c_free(*out)` | `!*out && !err` | none | none |
| `REWRITE_UPSTREAM` | moved member (rule 96), destroy first, early returns | `!*out && !err` | none | **null-only** |

Every callee row stays `Unknown`, never `Unsafe`
(`the_restoring_callees_own_row_keeps_its_refusal`). The r89 pin
`a_slot_bound_before_the_destroy_stays_refused` (the upstream order, slot
bound before the destroy) passes unchanged.

`QCore.OutSlotRewriteAfterOwnTest` models the paths of a body (first store ×
test × the scalar and the other slot), the short-circuit order of the
re-store, and the published mode through `QCore.MemberMoveOut.slotMode`.
`rewriteVectors` is the Rust `REWRITE_VECTORS`, one row per fixture in
`REWRITE_FILLS` order, each carrying the null run's distinct exits, whether
a path leaks and the mode; the unit test `the_rewrite_vectors_hold` runs the
same rows through `out_mode` and rule 85's `mode`. The theorems:
`rewrite_vectors_hold`, `the_restore_arm_reads_the_slot_null`,
`the_scalar_part_is_not_needed`, `the_rows_shape_overwrites_nothing`,
`a_published_mode_has_no_leak`,
`a_published_body_ends_with_one_object_or_null`, `only_mode_b_is_published`,
`a_restore_over_a_live_object_leaks`,
`a_borrowed_or_released_first_object_publishes_nothing`. There are no
placeholders and no project axioms.

## 4. The named rows

They stay `Unknown`, for the reasons the brief lists:

* **The destroy refusal (A).** The upstream body binds the slot (`*partitions
  = rko->rko_u.assign.partitions`) before `rd_kafka_op_destroy(rko)`. Rule
  11r(8) poisons the bound slot at that call, so rule 85's null run sees an
  `Ambiguous` slot and nothing validates. The fixture with the destroy first
  shows the rest of the body now reads.
* **The indirect accesses.** `rd_kafka_op_req2(rkcg->rkcg_ops, …)` reads a
  member of the unresolved `rd_kafka_cgrp_get` result, so the req2 result's
  stated owned member never applies, and `rko->rko_err` is a further
  indirect access.

Their reported rows are built outside validation, so their leaves are
unchanged as well (section 5).

## 5. Measurement

Each side ran from its own `git archive` tree and its own release
`quirin-audit` through `scripts/gate_slot.py audit`, over the prepared Fluent
Bit `046accf6` inputs (`private/fb-046accf6`, read-only;
[scripts/](scripts/): NULL-COUNT-GUARD's `run.sh`, `opt-in-current.sh`,
`system.sh`, `totals.py`, `moved.py` and `changed_rows.py` with the paths
changed and the build and routes run through the slot script, and r93's
`named_rows.py`). Raw outputs stay in the worktree's `private/m/`.

| route | side | binary sha256 | started / finished (UTC) | exit | Safe / Pending / Unknown / Unsafe | access rows / alone / leaves |
|---|---|---|---|---:|---|---|
| fluent-bit-system | base `e1b96cd04` | `7fb8b837…08e7f7` | 03:40:19 / 03:55:20 | 0 | 120 / 0 / 324 / 4 | 151 / 10 / 656 |
| fluent-bit-system | tip `e271dc297` | `6181da54…1c6597` | 07:18:35 / 07:25:03 | 0 | 120 / 0 / 324 / 4 | 151 / 10 / 656 |
| opt-in current | base | as above | 05:48:13 / 07:02:56 | 0 | 1,217 / 2 / 3,578 / 7 | 2,101 / 206 / 8,952 |
| opt-in current | tip | as above | 09:41:13 / 10:21:45 | 0 | 1,217 / 2 / 3,578 / 7 | 2,101 / 206 / 8,952 |

Report digests (sha256 of `resource-diagnostics.json`): system base
`cbee2aaf8dcffef983147d43f34a52ff7b0292908ebf144720c4e3d7fa08e7f7`, tip
`b1e11e3801c1e4b39d3b9855028fecec3b8f2e77ec1a64d5190672dd55824aed`; opt-in
base `0b8dfdb59a8e64232135fc3b2ca599ddf6a08f51c7b185a60afdb0cff4ac234e`, tip
`cc06d925f132ce3bb817029c66e4278da8a18d2e320fd37248492e7b8e35a3ec`.

* **Moved rows: none** on either route
  ([evidence/moved-rows-optin.jsonl](evidence/moved-rows-optin.jsonl),
  [evidence/moved-rows-system.jsonl](evidence/moved-rows-system.jsonl) are
  `{"moves": {}}`); no row changed any leaf
  ([evidence/changed-rows-optin.txt](evidence/changed-rows-optin.txt),
  [evidence/changed-rows-system.txt](evidence/changed-rows-system.txt) are
  empty). There is no `Unknown -> Safe` move to justify.
* **The named rows** keep their base leaves byte for byte
  ([evidence/named-rows-tip.txt](evidence/named-rows-tip.txt) equals
  [evidence/named-rows-base.txt](evidence/named-rows-base.txt)).
* **Against the prediction** (`none` on every route): held.
* **The measured tip** is the semantic commit `e271dc297`. The hook move
  `c2719f08d` only drops the reading from one more position (the deciding
  operand of a value connective, which also reached `planned_condition`), so
  it reads a subset of what was measured; the tip measurement moved nothing,
  and the base reads none of it.
* **Pinned routes** (`quirin-audit measure --declared`) cannot run on this
  host (no `build/cycle19` inputs or baselines). Not run; nothing is
  claimed for them.

## 6. Gate

Both runs: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base e1b96cd04 --out private/gate[-2]` (full mode: the diff reaches
`qcore-c-gateway`; Lean all, a proof root changed; no provider gate).
Records: [gate/gate-1.json](gate/gate-1.json),
[gate/gate-2.json](gate/gate-2.json); logs in the worktree's
`private/gate/` and `private/gate-2/`.

| step | run 1 at `e271dc297` | run 2 at `c2719f08d` |
|---|---|---|
| submodules, fmt, clippy | 0 / 0 / 0 | 0 / 0 / 0 |
| Rust suite (`run_test_binaries.py`) | **101**: 731 units, 10,604 passed, **4 failed**, 24 ignored | 0: 731 units, 10,608 passed, 0 failed, 24 ignored, 152 filtered |
| `reevaluation_probe` / `reevaluation_followup` | 0 / 0 | 0 / 0 |
| `check_lean_audits.py` | 0 (556 audits) | 0 (556 audits) |
| Python suite | **1**: 834 tests, 1 failure | 0: 834 tests |

Run 1's failures were this card's own:

* **Rust:** `reading_site_domain` (1) and `libc_reading_site_evidence` (3)
  failed with `artifact reference mismatch:
  crates/qcore-c-gateway/src/legacy_condition_desugar.rs`: that file's digest
  is a pinned reading-site artifact. `c2719f08d` moved the hook into
  `legacy_c.rs` and restored the file byte for byte.
* **Python:** `test_real_repository_passes_hygiene_and_index_checks`, the
  stale `docs/reports/INDEX.md` (the new report directory), regenerated by
  `python3 scripts/build_docs_index.py`.

No base failure was seen. Also run: the LLP64 fixture scan over the changed
test paths, exit 0 (0 counted); `python3 scripts/check_report_hygiene.py`
and `python3 scripts/apply_amendments.py integration-amendments.json --check
--profiles-base e1b96cd04`, both exit 0.

## Follow-ups

In [integration-amendments.json](integration-amendments.json):

* **OUT-SLOT-REWRITE-AFTER-OWN-TEST** is retired: the reading is decided and
  implemented (mode (b), with fixtures and Lean parity). The rows' remaining
  blockers are decision (A) and the indirect accesses, already recorded.
