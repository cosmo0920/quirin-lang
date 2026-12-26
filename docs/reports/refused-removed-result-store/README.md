# REFUSED-REMOVED-RESULT-STORE-ACCUSATION: a removal refused before its effect

Matrix follow-up `REFUSED-REMOVED-RESULT-STORE-ACCUSATION`, registered by
[FQ-71](../fq-71-return-position-premise-contract-route/README.md). Base
`8d1b6b17a`. Gateway rule **5l (7)** (new clause), Lean module
`QCore.RefusedRemoval`, locked suite `refused_removal_hand_on`.

## The defect and its cause

`other->head = z_detach(owner, item); q_free(item); q_free(owner);` with `other`
a formal was `Unsafe` (`CustodyConflict`) although the C is correct. The store
is refused at lowering, so `resource_removed(item, owner)` never applied.

The follow-up proposed marking the call's non-borrowed actuals unresolved, as
the B08 refused-store route does. Measured, that is not the missing step: W44's
hand-on rule already marks `owner` and, through its cascade, `item`. The
accusations do not read that mark. They read the stale **containment**:

- `q_free(item)` reports `CustodyConflict` on the `CONTAINED` bit;
- `q_free(owner); q_free(item);`, the other correct order, reports a
  `DoubleRelease`, because releasing the owner still released its contained
  child. This is a second wrong `Unsafe`, not named by the follow-up.

The B08 route avoids both only because it poisons every binding.

## The rule

A declared removal refused before its effect ends each containment it may have
ended: the child leaves the owner's set, becomes `LIVE`, and carries an
unresolved effect with everything it holds. An actual that denotes no settled
identity may denote any owner or child; one that does leaves alone what it does
not name. It applies at every point that skips the effect: a refused statement,
condition or return that calls the removal, a same-item result that is not
established (`legacy_detach::prepare`), and a parameter effect refused on its
owner or item. After one refused detach the owner is unresolved, so the next
`q_remove(owner, next)` is refused by the last two; without them that member was
accused in turn.

The node keeps its refusal, so no function becomes `Safe`. No field was added to
`AbstractState`, so rule 36b's frames are untouched. The removals a refused text
calls travel on the refusal itself (`RefusedWrites::Removing`, a new last
variant), so the reading is per statement, not per source line, and every
refusal without a removal serialises as before.

## Triage of `stored_owner_formal_chain_control`

Its `Leak` was **not validated**. `q_store(view, item)` under a caller-held
`view` is refused because the body holds no custody of `view`, but the call runs
and may take `item`. `attach_contained_resource` already withdraws the child for
an owner that is bound and unresolved; it returned before doing so when the
owner had no binding at all. The two cases now read the same.

## Moved rows

| Row (`tests/return_position_contract_route.rs`) | Before | After | Reason |
|---|---|---|---|
| `removed_result_formal_member_never_safe` (`:230`) | Unsafe: `CustodyConflict`, `UnknownAlias owner` | Unknown: the store's refusal | conflict read from the skipped removal |
| `stored_owner_formal_chain_control` (`:169`) | Unsafe: `Leak`, `UnknownAlias view` | Unknown: `UnknownAlias view` | leak claimed after a store of unknown effect |

Both lost accusations were unfounded. No row moved to `Safe`.

## Controls (`refused_removal_hand_on`, 27 cases)

`_withdrawn` is correct C, `_validated` a violation that holds whatever the
refused call did, `_admitted` the applied effect. Base verdicts were measured
with this suite on the base's sources.

| Case | Base | Tip |
|---|---|---|
| `detached_item_released_withdrawn` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `owner_released_first_withdrawn` | Unsafe: `DoubleRelease`, refusal | Unknown: refusal |
| `item_transferred_withdrawn` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `discarded_result_withdrawn` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `refused_condition_withdrawn` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `alias_released_withdrawn` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `unreadable_item_withdrawn` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `second_removal_withdrawn` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `second_detach_withdrawn` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `stored_under_formal_withdrawn` | Unsafe: `Leak`, refusal | Unknown: refusal |
| `double_release_beside_validated` | Unsafe: `CustodyConflict`, `DoubleRelease`, refusal | Unsafe: `DoubleRelease`, refusal |
| `double_release_elsewhere_validated` | Unsafe: `DoubleRelease`, `CustodyConflict`, refusal | Unsafe: `DoubleRelease`, refusal |
| `leak_beside_validated` | Unsafe: `Leak`, `CustodyConflict`, refusal | Unsafe: `Leak`, refusal |
| `stored_under_formal_leak_beside_validated` | Unsafe: `Leak`, refusal | Unsafe: `Leak`, refusal |
| `release_after_transfer_validated` | Unsafe: `CustodyConflict`, refusal | Unsafe: `ReleaseAfterEscape`, refusal |
| `use_after_release_beside_validated` | Unsafe: `UseAfterRelease`, `CustodyConflict`, refusal | Unsafe: `UseAfterRelease`, refusal |
| `item_use_after_release_undecided` | Unsafe: `CustodyConflict`, refusal | Unknown: refusal |
| `named_object_use_after_release_undecided` | Unknown: refusal | Unknown: refusal |
| `conflict_before_refusal_validated` | Unsafe: `CustodyConflict`, refusal | Unsafe: `CustodyConflict`, refusal |
| `other_member_conflict_validated` | Unsafe: `CustodyConflict`, refusal | Unsafe: `CustodyConflict`, refusal |
| `other_owner_conflict_validated` | Unsafe: `CustodyConflict`, refusal | Unsafe: `CustodyConflict`, refusal |
| `borrowed_actuals_conflict_validated` | Unsafe: `CustodyConflict`, refusal | Unsafe: `CustodyConflict`, refusal |
| `unevaluated_removal_conflict_validated` | Unsafe: `CustodyConflict`, refusal | Unsafe: `CustodyConflict`, refusal |
| `skipped_removal_conflict_validated` | Unsafe: `CustodyConflict`, refusal | Unsafe: `CustodyConflict`, refusal |
| `owner_already_released_validated` | Unsafe: `DoubleRelease`, refusal | Unsafe: `DoubleRelease`, refusal |
| `admitted_removal_admitted` | Safe: none | Safe: none |
| `admitted_member_store_admitted` | Safe: none | Safe: none |

**One real violation loses its `Unsafe`.** `item_use_after_release_undecided`
(`other->head = z_detach(owner, item); q_free(item); item->kind`) is a true use
after release. The base called it `Unsafe` only through the false
`CustodyConflict`; it never reported the use. The use reader declines every site
with an unresolved effect, as `named_object_use_after_release_undecided` shows at
the base with no removal involved. Accusing there needs evidence that the
release itself, not a cascade, ended the object, so it is a separate follow-up.

## Lean and binding

`QCore.RefusedRemoval` (11 audited theorems): the named item is no conflict, no
double release after its owner, and no leak; an unnamed item and another owner
keep their readings; earlier and second releases stay accused; no new leak or
conflict; never `Safe`; and `the_skipped_effect_accused_correct_releases` shows
both accusations without the rule. `tests/vectors/refused_removal.vectors.json`
(all 9 rows of the decision) binds `may_have_detached` to `mayHaveDetached`. The
reading of the refused text is an extraction premise (constraint 28).

## Reach

The only production `resource_removed` is `cJSON_DetachItemViaPointer`
(librdkafka); no provider contract declares `resource_stored`. No corpus audit
was run.

## Open

- `UNCONTRACTED-CALL-CONTAINMENT-ACCUSATION`: `foreign(owner, item);
  q_free(item);` with `foreign` uncontracted is still `Unsafe`
  (`CustodyConflict`; `DoubleRelease` in the other order). The same cause with
  no contract to say what was removed.
- `UNRESOLVED-SITE-USE-AFTER-RELEASE-UNDECIDED`: the row above.

## Files likely to conflict

`legacy_transfer.rs` (`attach_contained_resource`, `detach_contained_resource`,
the `Unknown` arm, the `Removed` arm), `legacy_c.rs` (`RefusedWrites`,
`refused_writes`), `docs/agents/rules/5l.md`, and the generated
`proof/QCore.lean`, `docs/agents/gateway.md`, `docs/agents/README.md`,
`docs/reports/INDEX.md`.

## Gate

Scoped card gate on `e9344ca74`
(`gate_scope.py --base 8d1b6b17a`, logs in the worktree's `private/gate/`):
**exit 1**, from failures the base already has.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean | 0 | 734 audits |
| python | 1 | 939 tests, 4 failed |
| rust-suite | 101 | 854 units; 12,332 passed, 6 failed, 27 ignored |
| both reevaluation probes | 0 | |
| Windows-target Clippy (gateway lib, both suites) | 0 | |
| LLP64 fixture scan | 0 | 0 found |

The Python failures are `test_the_census_covers_the_suite` and three tests of
`test_gateway_verdicts.py`, for suites with no lock that this card does not own.
Five Rust failures are `verdict_lock_matches` in `cg22_callback_open_actuals`,
`onigmo_user_crate_fixtures`, `openssl_nonnull_argument_premise`,
`retention_descriptor` and `source_review_unknown_sweep`: every difference is a
contract digest, no verdict or diagnostic. The sixth,
`bounds_contract::the_reserved_spellings_are_unused_by_tracked_contracts`
(`flb_opentelemetry_metrics.qv` uses `result_set`), fails identically on a clean
export of the base.
