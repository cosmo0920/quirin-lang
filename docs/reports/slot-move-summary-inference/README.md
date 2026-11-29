# SLOT-MOVE-SUMMARY-INFERENCE: the slot-move summary of a forwarding helper

Card SLOT-MOVE-SUMMARY-INFERENCE (user decision 2026-11-29). Base
`1c948fa14`. Commits: probe `b5f18cd87`, prediction `aec25d883`
([PREDICTION.md](PREDICTION.md)), semantic `e4db9711e`, then these
records.

**Published property and scope.** Custody (`c.custody`) on the opt-in
current route. The card amends gateway rule 12x in place and the contract
specification's C04.15 (items 2 and 3). It adds no clause, no property and no
rule id (106 stays unused), and changes no provider contract.

## 1. The follow-up at base

The matrix entry is current: no slot-move summary existed at base (`git grep`
of the crates for `slot_moves` writers: only the loader and declarations).
A caller's formal slot is passed through (rule 12x) only where the body names
it solely as whole actuals of **declared** slot-moving positions. A body that
also hands it to an undeclared helper is refused at every slot-moving call.

## 2. Probe (commit `b5f18cd87`)

`crates/qcore-c-gateway/tests/slot_move_interior_borrow/slot_move_summary.rs`
over the synthetic `sm_cat` (nullable) and the new nonnull fixture mover
`sm_grow`, pinned the base verdicts:

* the forwarding helper `g` itself is `Safe` (its formal is passed through);
* a caller handing it `&b` of an owned object is `Unknown`, and a helper
  forwarding to `g` and to the mover is refused at the mover (`g` is no slot
  mover);
* every near miss the brief lists (the slot read, stored, passed to a
  non-moving call, aliased, tested then moved, forwarded twice in one call,
  a defect elsewhere) leaves its caller non-`Safe`;
* **an unsound admission:** the helper published an *ordinary* W4 summary
  with the slot formal `Borrowed`, which hides the move. A caller handing it
  a slot rule 12x's table refuses read `Safe`: a NULL slot under the
  `nonnull` mover `sm_grow`, a string literal, a borrowed child
  (`sm_child`), and a by-value formal's address (`g(&s)`). The same slots
  handed to the mover directly are refused (`in_place_realloc.rs`).

## 3. The amendment (rule 12x, in place)

An undeclared body whose formal is mentioned at least once and only as whole
actuals at slot-moving positions (of a declaration, or of a summary
published earlier in the unit) **publishes its slot move, or nothing**:

* the decision is `crates/qcore-c-gateway/src/slot_move_summary.rs`
  (`forwarded`, `decide`; `SUMMARY_VECTORS`, `AGREEMENT_VECTORS`), its
  route-G reading `legacy_slot_move_summary.rs` (`infer`), consulted by the
  summary derivation before every other inference route;
* mentions are read as rule 13a's `only_slot_mentions` reads a declared
  mover's (`-` `>` one arrow, a member name after `.`/`->` is no mention);
* a passed-through formal: the body's ordinary W4 summary must validate with
  that formal `Borrowed`, and is published as a retaining declaration
  carrying `resource_slot_moved(s, n)`, `n` nullable only when every
  forwarded position is. It is withheld from the function map like a
  declaration, so callers decide its calls by rule 12x's table, the alias
  invalidation and the r95 co-actual refusal;
* a passed-through formal in a body that does not validate, or in a
  recursive call-graph component: **no summary by any route** (the recursive
  routes included, `slot_held` in `derive_custody_summaries`);
* no passed-through formal: every older route, unchanged.

Rule 13a's structural check is unchanged; it governs declarations, and a
summary meets it by construction. Contract specification C04.15 item 2 gains
the summary paragraph and item 3 drops the exclusion it replaces.

Tests (module of `tests/slot_move_interior_borrow.rs`, no new test target):
the probe's pins flipped where the card intends (the caller of `g`, the
two-level chain `h` → `g`, a helper with other formals and a result, the four
unsound `Safe`s now `slot-move-undecided`), the near misses and a recursive
helper and its caller non-`Safe`, the alias and co-actual refusals through a
summarised helper, a NULL slot under `nullable` and a caller's slot passed on
`Safe`, and the production `cfl_sds_cat_safe` declaration over the
`append_metric_value`/`format_metric` shape of `cmt_encode_text.c`.

## 4. Lean

`QCore.SlotMoveSummary` (`proof/QCore/SlotMoveSummary.lean`, audited by
`proof/AuditSlotMoveSummary.lean`), extending `QCore.SlotMove`:

* `the_summary_agrees_with_the_declared_clause`: on every state and every
  failure pattern of a non-empty run of forwarded calls, the run is the one
  declared move (`QCore.SlotMove.step` of `.move slot failed`), failed
  exactly when every call failed; so `QCore.SlotMove`'s theorems hold for the
  helper's call (`the_helper_keeps_the_slot_and_its_obligation`);
* `a_path_without_a_forward_is_the_failure_arm`: a path of the helper that
  forwards nothing (a branch not taken) is the declared clause's failure arm,
  so the summary covers every path of the body;
* `two_moves_are_one`, `a_summary_needs_every_mention_forwarded`,
  `a_nullable_summary_needs_every_forward_nullable`,
  `a_published_move_needs_a_validated_nonrecursive_body`,
  `no_passed_through_formal_is_ordinary`,
  `a_null_slot_moves_nothing_through_a_nullable_summary`,
  `a_null_slot_under_a_nonnull_summary_is_refused`;
* `summary_vectors_hold`, `agreement_vectors_hold`: the Rust vectors.

No `sorry`, no project axiom (`scripts/check_lean_audits.py`).

## 5. Measured

Opt-in current route (`--monkey-linked`, Fluent Bit 046accf6, the prepared
inputs `private/fb-046accf6`), base `1c948fa14` against tip `e4db9711e`, each
from its own `git archive` tree and release binary (`scripts/run.sh`,
`scripts/opt-in-current.sh`; the provider list is byte-identical on both
sides). Summary and digests: [artifacts/opt-in-summary.txt](artifacts/opt-in-summary.txt).

| | Safe | Pending | Unknown | Unsafe |
|---|---:|---:|---:|---:|
| base `1c948fa14` | 1,223 | 2 | 3,572 | 7 |
| tip `e4db9711e` | 1,223 | 2 | 3,572 | 7 |

**No status move** (`scripts/moved.py`), as predicted. Seven rows change
leaves only, all `Unknown` on both sides
([artifacts/opt-in-changed-rows.txt](artifacts/opt-in-changed-rows.txt)),
exactly the seven rows the prediction named:

| row | change |
|---|---|
| `cmt_encode_splunk_hec.c` `format_histogram_bucket`, `format_summary_metric` | +3 each: the calls to `format_metric_type`, now a summarised slot mover, refused (`buf` is not passed through: it is also handed to helpers that publish nothing) |
| `cmt_encode_text.c` `append_metric_value` | +1: the call to `append_summary_metric_value`, refused likewise |
| `cmt_encode_influx.c` `append_metric_value` | −1: its `buf` is now passed through (every mention forwards to `cfl_sds_cat_safe` or to the summarised `append_histogram_metric_value`/`append_summary_metric_value`), so its own `cfl_sds_cat_safe` call is no longer refused; the body does not validate (indirect access, unresolved identities), so it publishes **nothing** and stays `Unknown` |
| `cmt_encode_text.c` `append_variant_value` | +1: the call to `append_bytes_value(buf, value->data.as_bytes)` now reads its other actual as an indirect access |
| `ctr_encode_text.c` `format_array`, `format_attributes` | 5 leaves each re-attributed on the same lines (`format_string(buf, v->data.as_string, off)` and siblings): "unresolved resource identity `v`" → "indirect memory access is outside the resource projection" |

The prediction expected the influx row to gain a leaf; it lost one instead,
for the reason in the table. Every other expectation held. The ten helpers
`Safe` at base stay `Safe` and now publish slot-move summaries (the new
refusals name `format_metric_type` and `append_summary_metric_value`). The
slot-mover leaves r95 counted are 155 "neither `&NAME`…" (was 156) plus 9
`slot-move-undecided`, on 30 rows, and 7 more now name a summarised helper.

**Why the yield is zero.** Every one of the 31 slot-refused rows carries
other leaves, and the helpers they forward to are `Unknown` at base for
reasons outside this card (indirect member access, unresolved identities,
uncontracted callees such as `cmt_labels_count`, `cmt_time_from_ns`), or lie
in recursive components (`append_variant_value` ↔ `append_array_value` ↔
`append_kvlist_value`, `format_array` ↔ `format_attributes`), which publish
nothing by design. When those helpers validate, their callers are read
through their summaries with no further change here.

**System route:** not run. None of the eight `fluent-bit-system` files
calls a declared slot mover (the only `resource_slot_moved` declarations are
`cfl_sds_cat_safe`, `cfl_sds_printf` and ctraces' `sds_cat_safe`), so no body
there has a passed-through formal and the hook returns the older routes.
**Pinned routes** (`quirin-audit measure --declared`): refused on this host
(its inputs are absent); nothing fabricated.

## 6. Ledger

SLOT-MOVE-SUMMARY-INFERENCE retired: its DISCHARGE (a W4-validated slot-move
summary for a body whose slot formal is mentioned only at slot-moving
positions, with Lean parity, measured) is what rule 12x now does. The
remaining slot leaves are blocked by the helpers' own defects; none is a
missing summary.

## 7. Gate

`python3 scripts/gate_scope.py --base 1c948fa14` (through
`private/toolchain/env.sh`, raw output in the worktree's `private/gate/`),
over the tree with every semantic and Lean commit: submodules 0; fmt 0;
clippy `--all-targets -D warnings` 0; rust suite 0 (728 units, 10,533 passed,
0 failed, 24 ignored); `reevaluation_probe` 0, `reevaluation_followup` 0;
Lean audits 0 (548); Python suite **1** (834 tests, 1 failure:
`test_build_matrix_sections` `test_each_derived_dimension_matches_the_section_it_counts`,
`dimensions.named_followups` 1,155 against 1,154 entries). That failure is
present at base `1c948fa14` (the committed matrix there has the same
mismatch) and this card does not touch the matrix. Provider gate not
required (no `providers/` change). Report hygiene, the LLP64 fixture scan and
`apply_amendments.py --check --profiles-base 1c948fa14` exit 0.

The two opt-in measurement runs were started directly, not through
`scripts/gate_slot.py`; they ran to completion on the shared host.

## Increment paragraph

See `increment_paragraph` in
[integration-amendments.json](integration-amendments.json).

## Follow-ons

* No new follow-up. The helpers' own blockers (indirect member access,
  unresolved identities, uncontracted cmetrics/ctraces callees, recursion
  through `append_variant_value` and `format_array`) are general gateway
  limits, not slot-move gaps; this card registers nothing for them.
* `SLOT-MOVE-FIELD-SLOT`, `SLOT-MOVE-RETURN-CODE-SPLIT`,
  `CFL-SDS-PRINTF-SLOT-MOVE-FORMS`: open, unchanged.
* r95's note that a passed-through slot reads the helper's other formals as
  distinct from `*slot` is now closed for in-unit callers: a caller handing a
  summarised helper the slot's object in another actual is refused by the
  co-actual rule (pinned in `slot_move_summary.rs`).
