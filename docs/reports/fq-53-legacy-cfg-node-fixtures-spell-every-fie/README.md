# FQ-53: hand-built `LegacyCfg` and `LegacyCfgNode` fixtures get one home

Card FQ-53 discharges follow-up `LEGACY-CFG-NODE-FIXTURES-SPELL-EVERY-FIELD`
(STABILITY-REEVAL-3, wave 38). Base `24d4db098`, branch
`card/fq-53-legacy-cfg-node-fixtures-spell-every-fie`.

## Increment

**FQ-53 (2026-12-15).** Every hand-built `LegacyCfgNode` and `LegacyCfg` in
the gateway's tests spelled every field. So each card that added a field broke
its siblings' fixtures at integration. It happened with `loop_exit_edge` at
797661f3. At the fq5 landing, three `LegacyCfg` fields
(`correlated_guards`, `untracked_member_stores`, `scalar_observations`) caused
merge conflicts in every full-field literal. The fixtures now start from one
`#[cfg(test)]` home, `legacy_cfg_fixture.rs`, which provides
`LegacyCfgNode::fixture(instruction, successors, line, is_exit)` and
`LegacyCfg::fixture(function, entry, nodes)`. Each fixture overrides only the
fields it measures, using struct-update syntax. The one integration test,
which cannot see `#[cfg(test)]` items, starts from the analyzer's own CFG of
an empty body. A measured experiment added a dummy field to each type. The
compiler then refused only the two struct literals in the fixture module and
the six production construction sites, which deliberately spell every field.
It refused no test fixture. No production code, analysis output, verdict or
pin changed.

## What changed

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/legacy_cfg_fixture.rs` (new) | The two `pub(crate)` fixture constructors. The whole module is `#[cfg(test)]`. |
| `crates/qcore-c-gateway/src/legacy_c.rs` | The `#[cfg(test)] mod cfg_fixture;` declaration, placed beside the unit-test module at the end of the file and away from the struct definitions, so that field additions do not conflict with it textually. |
| `src/legacy_joined_provenance.rs` (tests) | The three `plain` closures call `LegacyCfgNode::fixture`. The three CFGs are `LegacyCfg { conditional_names: {p}, ..LegacyCfg::fixture("subject", 0, nodes) }`. |
| `src/legacy_storage_duration.rs` (tests) | The CFG and its node use the fixtures. |
| `src/legacy_self_link_init.rs` (tests) | The node uses `LegacyCfgNode::fixture`. |
| `src/legacy_lookup.rs` (tests) | Three nodes. The two with a `lookup` or `lookup_read` fact set that fact and take the rest from `..LegacyCfgNode::fixture(..)`. |
| `tests/unit/legacy_c.rs` | `alias_cfg`, `alias_exit` and `alias_node` use the fixtures. |
| `tests/unit/arm_obligations.rs`, `tests/unit/legacy_settled_leak.rs` | The empty CFG is `LegacyCfg::fixture(..)`. |
| `tests/unit/legacy_loop_generations.rs` | `acquire_node` uses `LegacyCfgNode::fixture`. |
| `tests/contract_dependencies.rs` (integration test) | `empty_cfg()` returns `analyze_legacy_c_translation_unit("void empty(void) { }", ..)`'s CFG for `empty`. `call()` and `row()` override `instruction`/`successors`/`line`/`is_exit` and `function`/`entry`/`nodes` on that base. |

**No production code changed** under `crates/*/src` or `compiler/src`. The
only non-test addition is the `#[cfg(test)]` module declaration. Every value
each fixture held is unchanged:

- Each fixture constructor sets exactly the values the replaced literals
  spelled: `None` for `lookup`, `lookup_read` and `loop_exit_edge`, and the
  type's `Default` for every source-derived `LegacyCfg` fact.
  `BTreeSet::new()` equals `Default::default()`.
- For the integration test, the empty-body base was checked field for field
  against the old literal by a temporary test, `fq53_temporary_base_equivalence`.
  It asserted that the base node carries no `lookup`, `lookup_read` or
  `loop_exit_edge`, and that the base CFG equals the old literal with every
  fact spelled empty. It passed, and it was removed before commit.

## Why no `Default`

Neither type derives `Default`. A defaulted `LegacyCfgNode::loop_exit_edge`
(`None`) on a loop header would let the custody work list's `Infeasible` arm
delete the loop's exit edge. A defaulted `LegacyCfg` fact would assert an
empty fact set where the source has facts. Both helpers are confined to a
`#[cfg(test)]` module, so a production path cannot reach them: a default
build fails to compile if any non-test code calls them. Each production
construction site keeps spelling every field:

- `legacy_cfg_builder.rs` (the node builder `push` and the `LegacyCfg` it
  returns);
- `legacy_recursion.rs::combine`;
- `legacy_in_place_custody.rs`;
- `legacy_member_release.rs::insert_before`.

The production struct-update sites in `legacy_transfer.rs` already derive
from a real node.

The follow-up cited `legacy_recursion.rs:432` as a fixture. That site, now at
`:563`, is production code: `combine`'s synthetic entry node. It stays, under
the brief's "production literals that must set every field can stay".

## Measured benefit (temporary experiment, not committed)

On the committed tip, a dummy field `fq53_dummy: u8` was added to
`LegacyCfgNode` and another to `LegacyCfg`. Then
`cargo check -p qcore-c-gateway --tests` was run in the build lane, in three
steps (logs `private/fq53/experiment{,2,3}.log`):

1. Dummy fields only (exit 101). The seven `E0063` (missing field) errors
   were all at production sites or the fixture module:
   `legacy_cfg_builder.rs:80` (`LegacyCfg`), `legacy_cfg_builder.rs:630`,
   `legacy_in_place_custody.rs:1146`, `legacy_member_release.rs:1234`,
   `legacy_recursion.rs:563`, and `legacy_cfg_fixture.rs:39` and `:55`.
2. The five production sites were also given the field (exit 101). The only
   errors left were `legacy_cfg_fixture.rs:39` and `:55`.
3. The fixture module's two literals were also given the field (exit 0).
   Every gateway test target compiles, including the unit tests,
   `contract_dependencies.rs` and every other integration test. No test
   fixture needed an edit.

At the base, the same addition would also have needed an edit at every
test-fixture literal this card replaced: the 20 sites listed above, which are
twelve node literals and closures and eight `LegacyCfg` literals across nine
files. Six of the eight `LegacyCfg` literals are among the files the fq5
integrator resolved by hand for each of its three new fields. The experiment
was reverted: the four production files were restored with `git checkout`,
and the dummy lines were deleted from `legacy_c.rs` and the fixture module.
After that, `grep fq53_dummy` found nothing.

## What stays open

Nothing for this follow-up. The production literals are deliberate, as stated
above. `LegacyFunctionSummary` literals in `tests/unit/arm_obligations.rs` and
`tests/contract_dependencies.rs` also spell every field. They are outside this
follow-up, and no measured integration failure has involved them, so this
card registers no follow-up for them.

## Lean, theorems and controls

There are no semantic changes, so no Lean change is needed (hard invariant 6
covers semantic changes only) and no theorems were added. The existing tests
are the controls: every replaced fixture's test still passes with the values
it had.

## Files likely to conflict

- The nine fixture files above. A sibling card that adds a field to
  `LegacyCfg` or `LegacyCfgNode` and also edits these full-field literals,
  such as FQ-28 `pass_guarded_sites` or FQ-41, will conflict here once. The
  resolution is to drop the sibling's added line in the fixture and to add the
  field once in `legacy_cfg_fixture.rs`.
- `legacy_c.rs`: the end-of-file test module region only.

## Gate

Recorded in the follow-up records commit after the scoped gate on `bad5f033d`.
