# FBA-4: LERI-PUBLISHED-ARM-LINK-MEMBER — check publication link member on rule 34's published arm

Card **FBA-4** (`LERI-PUBLISHED-ARM-LINK-MEMBER`), base `56f0bf31b`, measured tip `cda756fc3`, branch `card/fba-4`.

## Increment paragraph

**FBA-4 (`LERI-PUBLISHED-ARM-LINK-MEMBER`)** (rule 34's published arm, amended in rule 46; Lean `QCore.ElementLinkPremises`; [report](README.md)). `Operand::Published` now records the link member spelled by the publication actual (`&B->M` via `entry_member`), stored on `AbstractState::published_members` (joined by equality across arriving paths, cleared on `unpublish`/`forget`, and renamed in `legacy_loop_generations::rename`). At an element destroyer (`apply_destroyers`), rule 34's published arm admits a restored site only when `link_member::published_admits` holds: the destroyer declares a link member (`resource_unpublished(p, MEMBER)`) and every arriving path published the site through that same member. A mismatched member, an unrecorded or disagreed publication member, or a memberless destroyer refuses (`Unknown`, zero accusations; the refused entry pointer is marked unknown so the same call's subsequent release does not emit an unvalidated `ReleaseAfterEscape`). Lean parity extends `QCore.ElementLinkPremises` and `AuditElementLinkPremises.lean` with six theorems (`an_admitted_published_unlink_removes_the_object`, `a_mismatched_published_member_leaves_the_object_linked`, `an_unrecorded_publication_member_refuses`, `a_memberless_destroyer_takes_no_published_object`, `the_published_join_agrees`, `the_published_check_only_refuses`) and `publishedVectors` in `vectors_hold`, bound to `PUBLISHED_VECTORS` and five positive/negative fixtures in `crates/qcore-c-gateway/tests/link_member_premises.rs`. No existing pinned verdict or corpus row moved. New follow-up: `LERI-PRECONDITION-PUBLISHED-MEMBER`.

## What changed, file by file

- `crates/qcore-c-gateway/src/legacy_container_publication.rs`:
  - Added `#[serde(default, skip_serializing_if = "Option::is_none")] member: Option<String>` to `Operand::Published`, populated in `operands` using `entry_member(arg)`.
  - In `apply_with` (`Operand::Published`), records `member` in `state.published_members` when `Some`, or removes any stale entry when `None`.
  - In `apply_with` (`Operand::Unpublished`, published arm), when `destroyer` is true, checks `link_member::published_admits(link, published_member)`. On refusal, emits `link_member::published_refusal(...)`, marks the site unresolved via `refuse`, and sets `state.pointers[name].unknown = true` so the same call's subsequent `resource_released` step does not emit an unvalidated `ReleaseAfterEscape`.
  - Added `join_members` to join `published_members` by equality across arriving paths.
- `crates/qcore-c-gateway/src/legacy_link_member.rs`:
  - Added `published_admits(link: Option<&str>, published_member: Option<&str>) -> bool` and `published_refusal(...) -> String`.
  - Added `PublishedVector` and `PUBLISHED_VECTORS` (5 cases) and checked them in `tests::the_lean_vectors_hold`.
- `crates/qcore-c-gateway/src/legacy_forget_published.rs`:
  - `unpublish` removes `site` from `state.published_members`; `forget` clears `state.published_members`.
- `crates/qcore-c-gateway/src/legacy_transfer.rs`:
  - Added `published_members: BTreeMap<usize, String>` to `AbstractState` and called `container_publication::join_members` in `AbstractState::join`.
- `crates/qcore-c-gateway/src/legacy_loop_generations.rs`:
  - Updated `rename` so `state.published_members` follows `from -> into`, dropping `into` on disagreement or an unrecorded side (fail-closed).
- `crates/qcore-c-gateway/tests/unit/transfer_rules.rs`:
  - Added `member: None` to the test helper `link()` constructing `Operand::Published`.
- `crates/qcore-c-gateway/tests/link_member_premises.rs`:
  - Added `published_arm_checks_publication_link_member` with 5 positive and negative fixtures.
- `proof/QCore/ElementLinkPremises.lean` and `proof/AuditElementLinkPremises.lean`:
  - Added `publishedAdmits`, `publishedBefore`, `joinPublishedMember`, 6 theorems, `publishedVectors` in `vectors_hold`, and `#print axioms` audit entries.
- `docs/agents/rules/34.md`, `docs/agents/rules/46.md`, and regenerated `docs/agents/gateway.md`:
  - Documented the published-arm link-member check and its Lean parity.

## Lean theorems added

All six theorems and the extended `vectors_hold` are in `proof/QCore/ElementLinkPremises.lean` and audited in `proof/AuditElementLinkPremises.lean` (axioms: `[propext]` only; zero warnings, no `sorry`/`admit`, no project axioms):

1. `an_admitted_published_unlink_removes_the_object`: if an object is linked into list `L` only through member `p` (`throughOnly mem L p`) and `publishedAdmits link (some p) = true`, then `link = some m` and unlinking `m` removes the object from `L`.
2. `a_mismatched_published_member_leaves_the_object_linked`: if `throughOnly mem L p` and `p ≠ m`, unlinking `m` leaves the object linked in `L` and `publishedAdmits (some m) (some p) = false`.
3. `an_unrecorded_publication_member_refuses`: when no publication member is recorded (`none`), `publishedAdmits link none = false`.
4. `a_memberless_destroyer_takes_no_published_object`: when the destroyer names no link member (`none`), `publishedAdmits none publishedMember = false`.
5. `the_published_join_agrees`: `joinPublishedMember a b = some m` implies `a = some m ∧ b = some m`.
6. `the_published_check_only_refuses`: `publishedAdmits` only narrows `publishedBefore` (never widens admissions).
7. `vectors_hold` (extended): verifies `publishedVectors` (5 vectors) alongside `foreignVectors`, `initVectors`, and `heldVectors`.

## Rust binding and controls

- Unit test `legacy_link_member::tests::the_lean_vectors_hold` checks all 5 rows of `PUBLISHED_VECTORS` against `published_admits`, matching `QCore.ElementLinkPremises.publishedVectors`.
- Integration test `published_arm_checks_publication_link_member` in `crates/qcore-c-gateway/tests/link_member_premises.rs` runs 5 end-to-end C fixtures through Clang (LLP64 scan: 0 counted, 0 found):
  - `published-same-member`: `mk_list_add(&p->_head, &q->items); pair_destroy(p);` → `Safe`, 0 accusations.
  - `published-other-member`: `mk_list_add(&p->_rotate, &q->rotated); pair_destroy(p);` → `Unknown` with member-mismatch refusal, 0 accusations.
  - `published-joined-member-disagreement`: `_head` on one branch, `_rotate` on the other, then `pair_destroy(p);` → `Unknown` with unrecorded-single-member refusal, 0 accusations.
  - `published-joined-member-agreement`: `_head` on both branches, then `pair_destroy(p);` → `Safe`, 0 accusations.
  - `published-memberless-destroyer`: `mk_list_add(&e->_head, &q->items); bare_destroy(e);` → `Unknown` with memberless-destroyer refusal, 0 accusations.

## What stays open

- `LERI-PUBLISHED-ARM-LINK-MEMBER` is **discharged** and retired in [integration-amendments.json](integration-amendments.json).
- Out of scope (registered as a new follow-up): **`LERI-PRECONDITION-PUBLISHED-MEMBER`** — rule 91's `legacy_carried_link::check_preconditions` (`crates/qcore-c-gateway/src/legacy_carried_link.rs:467`) still admits a published site (`state.published.contains(&site)`) without comparing `contract.link_preconditions`'s member against `state.published_members.get(&site)`.

## Findings

1. **Refused destroyer on a published site must not accuse `ReleaseAfterEscape`.** When `apply_destroyers` refused a published site on `published-other-member` without marking `state.pointers[name].unknown = true`, the same call's subsequent `apply_contract_call` saw `state.resources[site] == ESCAPED` and emitted `ReleaseAfterEscape` (`Unsafe`). Marking `pointer.unknown = true` on the refused entry converts the call cleanly to fail-closed `Unknown` (`Unsupported` + `UnknownAlias`) with 0 accusations, matching the foreign-element refusal arm.
2. **Rule 91's `check_preconditions` published arm.** `crates/qcore-c-gateway/src/legacy_carried_link.rs:467` checks `state.published.contains(&site) && state.resources.get(&site) == Some(&ESCAPED)` without comparing the publication's link member against the callee's `requires resource_links_valid(p, MEMBER)`. Recorded as `LERI-PRECONDITION-PUBLISHED-MEMBER`.
3. **Verdict movement.** No existing pinned test, verdict lock, or corpus row moved.

## Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_container_publication.rs` (shared with FBA-5)
- `crates/qcore-c-gateway/src/legacy_link_member.rs` (shared with FBA-5)
- `crates/qcore-c-gateway/tests/link_member_premises.rs` (shared with FBA-5; FBA-4's test is appended at the end)
- `proof/QCore/ElementLinkPremises.lean` and `proof/AuditElementLinkPremises.lean` (shared with FBA-5; FBA-4's additions are additive)
- `docs/agents/rules/34.md`, `docs/agents/rules/46.md`, and generated `docs/agents/gateway.md` / `docs/reports/INDEX.md` (integrator regenerates generated files)

## Gate table

Scoped card gate on tip `d48bda539` (implementation `cda756fc3` plus this report), `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 56f0bf31b --out private/gate-r2`: exit 0, `gate_scope: 8 steps passed`; summary in [gate.json](gate.json), logs under the worktree's `private/gate-r2/`.

| Step | Exit | Counts |
| --- | --- | --- |
| submodules | 0 | 1 submodule |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (`cargo clippy --all-targets -- -D warnings`) | 0 | |
| lean (4 scoped modules) | 0 | 4 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 922 tests, 0 skipped |
| rust-suite | 0 | 760 units, 11071 passed, 0 failed, 25 ignored |
| probe-reevaluation_probe | 0 | |
| probe-reevaluation_followup | 0 | |

Other checks:

| Command | Exit | Result |
| --- | --- | --- |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 652 Lean audits passed |
| `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | |
| LLP64 fixture scan over the card's test diff | 0 | 0 counted, 0 found |
| `apply_amendments.py integration-amendments.json --check` | 0 | valid |
| `check_report_hygiene.py`, `build_docs_index.py --check`, `gen_rule_docs.py --check` | 0 | |

An earlier scoped run on `cda756fc3` (worktree `private/gate/`) failed its Python step on two tests: the report index was stale because this report directory was being written during the run, and `test_gate_slot_starvation`'s resident-RSS threshold (46424 KiB < 65536 KiB) under host load. Both passed in the run above.
