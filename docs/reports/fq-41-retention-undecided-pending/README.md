# FQ-41: a named undecided retention is Pending

**Increment.** Card FQ-41 (follow-up `RETENTION-UNDECIDED-PENDING`, triaged
by FT-3, effort S, area gateway; base `24d4db098`). Gateway rule 12t refused
every retention it could not decide as `retention-undecided`, which was
`Unknown`. USER DECISION 2026-10-05, recorded verbatim in the contract
specification (C04.14) and in the
[CALLEE-RETENTION-CLASS1 report](../archive/language-and-tooling/callee-retention-class1/README.md):
"(b) a pointer retained in a holder → a new `retained_by(P, holder)` clause:
the caller keeps custody but must establish that `P`'s object outlives the
holder (or the holder is reset or destroyed first), otherwise Pending or
Unknown, never Safe". This card uses exactly that permission and no wider
one: a call-site refusal that names both the retained actual and the holder
is held for one named act, a review that the holder does not outlive the
object (or is reset or destroyed before it is released), and is `Pending`.
Every other retention refusal stays `Unknown`. Rule 12t is amended in place;
no new rule.

## Check before building

`git log --oneline 24d4db098 --grep RETENTION-UNDECIDED-PENDING` is empty;
the follow-up is open in `acceptance_matrix.json`; no held-call form, reason
category or `review_holds` entry named a retention at the base
(`legacy_verdict::is_held_call` read the review, pin and 38g frame holds
only). The follow-up text was current.

## What changed

| File | Change |
| --- | --- |
| `crates/qcore-c-gateway/src/retained_by.rs` | `named_undecided_retention` (strict parse of `undecided_description`; retained actual, holder and callee all spelled, not `?`, no backtick); `with_retention_reviews_accepted` / `review_accepted` (thread-local scope for the hypothetical second analysis only) |
| `crates/qcore-c-gateway/src/legacy_verdict.rs` | `is_retention_hold`; `is_held_call` reads it, so `diagnostic_verdict` is `Pending` for the hold and the fold joins it as a held call |
| `crates/qcore-c-gateway/src/legacy_retained_by.rs`, `legacy_callback_route.rs` | each named call-site refusal (three operand-reading sites, the transfer's `Decision::Undecided`, the registry element route) is discharged with no record when, and only when, the review is accepted |
| `crates/qcore-c-gateway/src/legacy_review_standing.rs` | a unit with a `Pending` row holding a retention runs its second analysis with the reviews accepted (also when nothing is held by a contract); every reason that would stand joins the row as before |
| `crates/qcore-c-gateway/src/legacy_c.rs` | projection summary counts the holds apart: `, N retention(s) held for a lifetime review` (only when N > 0) |
| `crates/qcore-schemas/src/reason.rs`, `verdict.rs` | `ReasonCategory::RetentionUndecided` (`retention-undecided`, analyser, human-resolvable), `PendingReason::RetentionUndecided`; summary component parsed in order after the pin component; classified `retention-undecided` only when no unsupported operation, alias or conflict remains, otherwise `unsupported-syntax` exactly as the same summary was before |
| `crates/qcore-schemas/tests/reason_codes.rs` | five classified summaries, five refused ones (zero, malformed, misplaced, repeated, a per-call refusal) |
| `crates/qcore-audit/src/review_hold_reasons.rs` | `review_holds` lists each distinct held retention (scope `retention`, `retained`, `holder`, the review, reason code `retention-undecided`) after the declaration entries; unit test |
| qcore-schemas 31.0.0 → 32.0.0 | README section; every `Cargo.toml`/`Cargo.lock` naming it (both workspaces and the w3 provider fixture); `architecture.md`, provider-plugin README, `acceptance_matrix.json` `versions.qcore_schemas_rust_api` |
| `proof/QCore/ReasonCategory.lean`, `proof/AuditReasonCategory.lean` | fourteenth category, fifth human-resolvable (`exactly_five_categories_are_human_resolvable`), family `projectionHeldRetentionReview` |
| `proof/QCore/RetentionUndecidedPending.lean`, `proof/AuditRetentionUndecidedPending.lean`, `proof/QCore/Vectors/RetentionUndecidedPendingVectors.lean` (generated), `proof/QCore.lean` (generated) | new model, below |
| `crates/qcore-c-gateway/tests/vectors/retention_undecided_pending.vectors.json` | single-source `isHold` vectors (seven forms) |
| `crates/qcore-c-gateway/tests/retention_undecided_pending.rs` + lock | new locked suite (9 cases) |
| `callee_retention_class1`, `cell_protocol_fb_declarations`, `descriptor_cell_protocols`, `libc_gap_declarations`, `retention_null_constant` | migrated to verdict locks (each pinned a row this card moves); removed from `LEGACY_UNLOCKED_GATEWAY_TESTS` |
| `embedded_list_borrowed_container`, `reader_gaps`, `retention_static_object` | locks re-synced; assertions state the rule |
| `docs/agents/rules/12t.md` (+ generated `gateway.md`), `docs/QCORE_SPEC_r0_3.md` (Pending definition, L21.1 table and subset), `docs/QCORE_CONTRACT_SPEC_r0_3.md` (C04.14) | amendments |

Changes under `crates/*/src` are semantic (the card's verdict change), not
extractions.

## Why the standing check matters

A held retention refuses its whole call and marks the state unmodelled, so a
leak or refusal after it is not seen. `Pending` claims that the named act
alone stands between the row and `Safe` (§L21.2), so the existing
REVIEW-HOLD-STANDING mechanism is reused: the unit is analysed again with the
reviews accepted (the retention discharged with no record, the call applying
its custody contract), and every `Unknown` or `Unsafe` reason there joins the
row as an `Unknown` standing reason. Measured in the new suite:
`hold_masks_a_leak` (a hold plus an unreleased allocation) is `Unknown` with
the standing leak, and `libc_gap_declarations`' `set_heap` stays `Unknown`
for the same reason, while `set_formal` becomes `Pending`. Without this,
`legacy_review_standing` would have failed the rows closed ("nothing is held
for a human act").

The leaf-level change does not alter any withdrawal of rule 74c: every
refused release that marks an identity records its own `Unknown` leaf
(`resource_action`'s refusing branches), so `Held::settle`'s `unknown_leaf`
does not depend on a retention leaf.

## Theorems (`QCore.RetentionUndecidedPending`)

`the_retention_reason_is_human_resolvable`,
`the_retention_reason_never_supports_unsafe`; `a_named_hold_is_pending`,
`pending_iff_named` (exactly the named form is `Pending`),
`every_other_form_is_unknown`, `no_form_is_safe`, `no_form_is_unsafe`;
`a_row_with_a_hold_is_never_safe`,
`an_unknown_leaf_keeps_the_row_above_pending`,
`a_violation_keeps_the_row_unsafe`, `pending_only_if_every_leaf_is_a_hold`,
`only_named_holds_make_a_pending_row`,
`a_hold_beside_an_exit_refusal_is_unknown`; the standing check, instantiated
from `QCore.ReviewHoldStanding`: `a_hold_beside_a_standing_refusal_is_unknown`,
`an_alleged_violation_behind_a_hold_is_unknown`,
`a_held_row_is_never_published_safe`; generated `form_vectors_hold`. Rust
binding: `tests/retention_undecided_pending.rs::form_vectors_hold` maps each
vector form to its real refusal text and checks `is_retention_hold`,
`is_held_call` and `diagnostic_verdict` against it. No `sorry`, no project
axioms (axioms: `propext`, `Quot.sound`).

## Controls (locked suite `retention_undecided_pending`)

| Case | Verdict |
| --- | --- |
| `formal_holder`, `global_holder`, `two_holds` (named holds only) | Pending |
| `hold_beside_unknown` (plus an uncontracted call) | Unknown |
| `tracked_holder_escapes` (exit refusal) | Unknown |
| `hold_masks_a_leak` (standing leak from the accepted review) | Unknown |
| `violation_beside_hold` (double release) | Unsafe |
| `frame_holder_decided`, `literal_in_global` | Safe (unchanged) |

## Measured verdict movement (fixtures)

Every moved row is `Unknown -> Pending`, with byte-identical diagnostics, and
its only leaves are named retention holds; nothing moved to or from `Safe` or
`Unsafe`.

| Suite | Rows moved |
| --- | --- |
| `retention_static_object` (lock re-pinned) | `block_extern`, `block_static`, `cast_global`, `formal_shadow`, `later_block_shadow`, `local_shadow`, `thread_global` |
| `embedded_list_borrowed_container` (lock re-pinned) | `a_retention_in_the_callers_container_stays_undecided#01..#03` (the CG10 interceptor shape) |
| `reader_gaps` (lock re-pinned) | `rule_71_reads_a_logical_and_before_a_parenthesised_name_as_no_address#01` (the `rd_kafka_interceptor_add_on_*` shape) |
| `retention_null_constant` (new lock) | `formal_maybe_null`, `local_maybe_null`, `non_null_cast`, `not_structural` |
| `callee_retention_class1` (new lock) | `global_heap`, `unknown_holder` (recorded once per replaying test) |
| `libc_gap_declarations` (new lock) | `set_formal`, `set_then_free`, `local_buffer` |
| `cell_protocol_fb_declarations`, `descriptor_cell_protocols` (new locks) | the three `mk_event_channel_create` creators |

The other 77 gateway suites that mention retention or `Pending` (and the
gateway library tests, 1,824) pass unchanged.

## Corpus prediction (not measured here; no STATUS edit)

Not measured on the corpus in this worktree (the shared audit slot was held
by another card's pinned corpus run). Predicted from the follow-up's sizing at
corpus `a43d02cb`: of the 16 functions carrying the leaf, the 11 whose only
leaf is a named hold (seven LZ4 wrappers over a formal holder, two lz4frame
blocks over a cast holder, the two `flb_input_chunk_ring_buffer_enqueue*`)
move `Unknown -> Pending` unless the standing check finds a reason the
accepted review leaves; system 2 rows likewise. The CG10 rows
(`rd_kafka_conf_interceptor_add_on_*`, `rd_kafka_AdminOptions_*`) move only if
their sole leaf is the named call-site form; their access-gate leaves are
read by the fixtures above as the named form. Safe counts cannot move;
Pending rises and Unknown falls by the same number. The integrator measures.

## Findings

- `libc_gap_declarations::set_then_free` (store into the thread-specific
  slot, then `free`) is `Pending`: the accepted review says the slot is reset
  before the release, which is exactly the act the decision names. It is not
  `Safe`.
- The standing reason's text still says "with every held declaration in force
  as written" when the held act is a retention review; recorded in
  `RETENTION-HOLD-RUN-SECTION`.

## Follow-ups

- `RETENTION-HOLD-RUN-SECTION` (registered): a run-wide section counting held
  retentions (as `pending_human_review` does for declarations, composed across
  checkpoints) and standing-reason wording that names the retention review.
- `RETENTION-EXIT-UNDECIDED-PENDING` (registered, needs a user decision): the
  exit refusals (a holder that may outlive the frame), including CB-4's
  withheld leak, stay `Unknown`; whether any of them is one named act is not
  decided by the 2026-10-05 decision alone.

## Files likely to conflict

All `Cargo.toml`/`Cargo.lock` naming qcore-schemas (any concurrent schema
bump), `crates/qcore-schemas/README.md`, `scripts/gateway_verdicts.py`
(allowlist), `docs/agents/rules/12t.md`, `docs/QCORE_SPEC_r0_3.md` §L21,
`proof/QCore/ReasonCategory.lean`, generated `proof/QCore.lean` and
`docs/agents/gateway.md`.

## Integration fix (FQ10)

On the FQ10 merged tip (`integrate/fq10`, over main `a93db4269`, which had
gained FQ-34's retained descriptors), the named-hold parser also read FQ-34's
descriptor refusals: the eight `retention-undecided` rows of the locked
`retention_descriptor` suite (`arithmetic_actual`, `caller_holder`,
`constant_minus_one`, `constant_zero`, `global_holder`,
`global_holder_constant`, `rebound_formal`, `untested_sentinel`) moved
`Unknown -> Pending`, and the adversarial case
`retained-descriptor-constant-zero` (allowed `Unknown`/`Unsafe`) returned
`Pending`. The 2026-10-05 decision this card uses names "a pointer retained in
a holder"; a descriptor (an `i32` of `resource_kind(fd, descriptor)`, C04.14
"Retained descriptors") is not one, so the move is outside the card's
permission. The fix keeps those rows at main's `Unknown`: a descriptor
retention's undecided refusal is now spelled ``call to `F` retains descriptor
`P` in `H`, …`` (`retained_by::descriptor_undecided_description`), at the
call-site refusal and at the transfer's `Decision::Undecided` (positions
carried in the new `Operands::descriptors`, serialized and printed only when
non-empty); `named_undecided_retention` and `review_accepted` never read it.
`QCore.RetentionUndecidedPending` gains the form `callSiteDescriptor` (no hold;
`a_descriptor_refusal_is_unknown`) and the vector `call_site_descriptor`. The
`retention_descriptor` lock's eight diagnostics are re-synced to the new
spelling; every verdict stays `Unknown`. CB-4's withheld exit leak
(`retention_path_exit_leak`) and FQ-34's exit and released-while-held rows were
already `Unknown` on the merged tip and are unchanged. Whether a descriptor
retention may be one named review is follow-up
`RETENTION-DESCRIPTOR-UNDECIDED-PENDING` (needs a user decision).

## Gate

See the table in [the gate record](#scoped-card-gate) below.

### Scoped card gate

| Step | Command | Exit | Notes |
| --- | --- | --- | --- |
| Lean (targeted) | `gate_slot.py lean -- gate_lean.py --module QCore.RetentionUndecidedPending --module QCore.Vectors.RetentionUndecidedPendingVectors --module QCore.ReasonCategory --audit AuditRetentionUndecidedPending.lean --audit AuditReasonCategory.lean` | 0 | 3 targets, 2 audits |
| Gateway targeted | `cargo test -p qcore-c-gateway --lib` + 85 suites | 0 after re-pin | 8 suites moved as tabled; locks synced |
| schemas / audit | `cargo test -p qcore-schemas -p qcore-audit --lib --test reason_codes --test pending_review_report --test checkpoint_cli` | 0 | |
| Clippy | workspace `--all-targets -D warnings`; Windows target on the three crates | 0 / 0 | |
| Locks | `gateway_verdicts.py check --base 24d4db098` | 0 | 31 locks |
| Python | `test_gateway_verdicts`, `test_build_matrix_sections` | 0 | |
| LLP64 scan | `llp64_fixture_scan.py --stdin` | 0 | 0 counted |
| Gateway, all suites | `cargo test -p qcore-c-gateway --tests --no-fail-fast` (build slot) at `970488366` | 0 | 345 test binaries' results ok, 0 failed (`private/logs/gw-all.log`) |
| Scoped gate | `gate_scope.py --base 24d4db098 --out private/gate` at `970488366` | stopped | fmt 0, clippy 0, Lean 0 (669 audits), python OK, submodules OK, provider fmt/clippy/package build/verify 0; rust-suite step never left the queue (pinned corpus audit holding the audit slot about an hour, four rust-suites ahead) and was stopped; the supervisor runs the Rust suite on the merged tip |
