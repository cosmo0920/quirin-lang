# FBA-5-PLAIN-UNLINK-MEMBER: plain foreign unlink link-member check

Card **FBA-5-PLAIN-UNLINK-MEMBER** (Batch FB-A, base `56f0bf31b`, implementation commit `059568880`). Discharges `LERI-PLAIN-UNLINK-MEMBER` (registered by `LERI-HELD-AND-LINK-MEMBER-PREMISES`). Gateway rules **10f(2)** and **46** amended; Lean `QCore.ElementLinkPremises` and `AuditElementLinkPremises.lean` extended; positive and negative controls added in `crates/qcore-c-gateway/tests/link_member_premises.rs`.

## Increment paragraph

**FBA-5-PLAIN-UNLINK-MEMBER** (Batch FB-A, base `56f0bf31b`, discharges `LERI-PLAIN-UNLINK-MEMBER`; gateway rules 10f(2) and 46 amended, Lean `QCore.ElementLinkPremises`; [report](README.md)). Rule 10f(2)'s plain foreign unlink (`mk_list_del(&E->F)`) now keeps the entry actual's spelled member `F` via `link_member::unlink_link(is_destroyer, declared, spelled)` (element destroyers read only their declared `resource_unpublished(p, MEMBER)`, while plain unlinks read `entry_member`) and requires `link_member::admits(foreign, link)` in `apply_with` — the same exact-match check against every `container_of` binding member in `Foreign::members` that rule 46 applied only to element destroyers. A plain foreign unlink naming another member, an element bound through mixed members, or a plain unlink naming no member (`raw_del(p)`) refuses fail-closed (`while the call unlinks M` / `names no link member`) with zero accusations; no pinned verdict or existing test expectation moved. Added positive and negative controls in `crates/qcore-c-gateway/tests/link_member_premises.rs`, `PLAIN_UNLINK_VECTORS` unit tests in `legacy_link_member.rs`, and 6 audited Lean theorems in `QCore.ElementLinkPremises` / `AuditElementLinkPremises.lean` (`plain_unlink_only_refuses`, `an_admitted_plain_unlink_removes_the_element`, `a_plain_unlink_of_another_member_refuses_and_leaves_linked`, `a_plain_unlink_without_member_refuses`, `a_memberless_destroyer_ignores_spelled_member`, `plain_unlink_vectors_hold`).

## What changed, file by file

- `crates/qcore-c-gateway/src/legacy_link_member.rs`:
  - Added `unlink_link(destroyer, declared, spelled)` so element destroyers read only their declared `resource_unpublished(p, MEMBER)` while plain unlinks read the entry actual's spelled member (`entry_member`).
  - Extended `foreign_refusal` with `destroyer: bool` so element-destroyer diagnostics keep `while the declaration …` byte-identically while plain-unlink refusals report `while the call unlinks \`M\`` or `while the call names no link member`.
  - Added `foreign_unlink_before`, `foreign_unlink_admits`, and `PLAIN_UNLINK_VECTORS` (7 vectors) checked by `the_lean_vectors_hold`.
- `crates/qcore-c-gateway/src/legacy_container_publication.rs`:
  - In `operands`, `ContainerEffect::Unpublished` now populates `Operand::Unpublished::link` via `link_member::unlink_link(is_destroyer, declared, spelled)`, preventing a memberless destroyer from inheriting a spelled `&E->F` argument while keeping `entry_member` for plain unlinks.
  - In `apply_with`, removed the `destroyer &&` guard on the foreign-element link-member check (`Ok(None) if !link_member::admits(foreign.as_ref(), link)`), so both element destroyers and plain foreign unlinks require every `container_of` binding member in `Foreign::members` to equal the unlinked member.
- `crates/qcore-c-gateway/tests/link_member_premises.rs`:
  - Added `raw_del(void *entry)` (a plain unlink taking a bare pointer) and four new fixtures in `FIXTURES` (one positive control, three negative controls).
- `proof/QCore/ElementLinkPremises.lean` and `proof/AuditElementLinkPremises.lean`:
  - Added `EntrySpelling`, `entryMember`, `unlinkLink`, `foreignUnlinkBefore`, `foreignUnlinkAdmits`, `plainUnlinkVectors`, and 6 audited theorems.
- `docs/agents/rules/10f.md`, `docs/agents/rules/46.md`, and generated `docs/agents/gateway.md`:
  - Recorded the plain-unlink member check amendment and regenerated `docs/agents/gateway.md` with `python3 scripts/gen_rule_docs.py`.

## Theorems added (`QCore.ElementLinkPremises`, audited in `AuditElementLinkPremises.lean`)

1. `plain_unlink_only_refuses`: fail-closed monotonicity — if `foreignUnlinkAdmits` admits an entry, `foreignUnlinkBefore` already admitted it (no `Unknown -> Safe` transition).
2. `an_admitted_plain_unlink_removes_the_element`: under `throughOnly mem L f` (P-CRR-MEMBER) and `f ∈ members`, an admitted plain foreign unlink names a member `m` whose unlink removes the element from list `L`.
3. `a_plain_unlink_of_another_member_refuses_and_leaves_linked`: when `f ≠ m`, unlinking `m` leaves the element linked in `L`, was admitted before (`foreignUnlinkBefore false none [f] = true`), and now refuses (`foreignUnlinkAdmits false none (some m) [f] = false`).
4. `a_plain_unlink_without_member_refuses`: a plain foreign unlink naming no member (`none`) always refuses.
5. `a_memberless_destroyer_ignores_spelled_member`: a memberless element destroyer (`declared = none`) always refuses even if the call spells a member.
6. `plain_unlink_vectors_hold`: proves the 7-row `plainUnlinkVectors` table matching Rust's `PLAIN_UNLINK_VECTORS`.

## Rust binding and controls

- Unit tests (`crates/qcore-c-gateway/src/legacy_link_member.rs`): `the_lean_vectors_hold` checks all 7 rows of `PLAIN_UNLINK_VECTORS` against `foreign_unlink_before` and `foreign_unlink_admits`, matching `QCore.ElementLinkPremises.plain_unlink_vectors_hold`.
- Integration fixtures (`crates/qcore-c-gateway/tests/link_member_premises.rs`, all 0 accusations, LLP64 scan `0 counted, 0 found`):
  - `plain-foreign-unlink-same-member` (positive control): `mk_list_entry(it, struct pair, _head)` + `mk_list_del(&p->_head)` -> `Safe`.
  - `plain-foreign-unlink-other-member` (negative control): `mk_list_entry(it, struct pair, _rotate)` + `mk_list_del(&p->_head)` -> `Unknown` (`unlink by \`mk_list_del\` of \`p\`, whose list links it through \`_rotate\`, while the call unlinks \`_head\``).
  - `plain-foreign-unlink-mixed-binding-members` (negative control): `p` bound through `_head` and `_rotate`, unlinked via `mk_list_del(&p->_head)` -> `Unknown` (`while the call unlinks \`_head\``).
  - `plain-foreign-unlink-no-member-spelled` (negative control): `mk_list_entry(it, struct pair, _head)` + `raw_del(p)` -> `Unknown` (`while the call names no link member`).
- Existing `container_root_reach.rs` (14 tests) and `link_member_premises.rs` (6 tests): all pass with zero moved verdicts or expectations.

## What stays open

- `LERI-PLAIN-UNLINK-MEMBER` is fully discharged and retired in [integration-amendments.json](integration-amendments.json).
- `LERI-PUBLISHED-ARM-LINK-MEMBER` (rule 34's published arm) is owned by sibling card FBA-4.
- `P-CRR-MEMBER` (that the element is linked into the iterated list through its `container_of` binding member) and `P-CRR-LINKED` (that no intervening call unlinked it) remain rule 10f's stated premises; faithful lexical reading of `&E->F` and Rust–Lean correspondence remain trust boundary 28's.

## Findings

- `operands` previously used `contract.link_members.get(&index).cloned().or_else(|| entry_member(argument(index)))`, which would let a memberless element destroyer fall back to a spelled `&E->F` argument if one were ever passed. Restricting `unlink_link` by `is_destroyer` closes that edge case fail-closed.
- No pinned verdict, lock, vector, or existing test expectation moved.

## Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_container_publication.rs` (FBA-4 also touches LERI rules)
- `crates/qcore-c-gateway/src/legacy_link_member.rs` (FBA-4)
- `crates/qcore-c-gateway/tests/link_member_premises.rs` (FBA-4)
- `proof/QCore/ElementLinkPremises.lean` and `proof/AuditElementLinkPremises.lean` (FBA-4 if it extends the same module)
- `docs/agents/rules/46.md` and generated `docs/agents/gateway.md` (FBA-4; `gateway.md` is regenerated by `python3 scripts/gen_rule_docs.py`)
- `docs/reports/INDEX.md` (regenerated by `python3 scripts/build_docs_index.py`)

## Gate

Scoped card gate on implementation commit `059568880` (`sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 scripts/gate_scope.py --base 56f0bf31b --out <worktree>/private/gate`), [gate.json](gate.json), Clang recording [gate/clang-version.txt](gate/clang-version.txt) (`Ubuntu clang version 21.1.8 (6ubuntu1)`): **Exit 0 (8/8 steps passed)**. Selection: full Rust suite (diff reaches `qcore-c-gateway`), 4 Lean modules/audits (`QCore.ElementLinkPremises` and importers), Python suite.

| Command / Step | Exit | Counts / Notes | Log / Receipt |
|---|---|---|---|
| `gate_scope.py` — `submodules` | `0` | 1 submodule (`third_party/libevent`), clean | `private/gate/submodules.log` |
| `gate_scope.py` — `fmt` (`cargo fmt --all -- --check`) | `0` | clean | `private/gate/fmt.log` |
| `gate_scope.py` — `clippy` (`cargo clippy --all-targets -- -D warnings`) | `0` | clean | `private/gate/clippy.log` |
| `gate_scope.py` — `lean` (`gate_lean.py` on 4 modules / 4 audits) | `0` | 4 audits passed | `private/gate/lean.log` |
| `gate_scope.py` — `python` (`unittest discover -s scripts/tests`) | `0` | 922 tests, 0 skipped | `private/gate/python.log` |
| `gate_scope.py` — `rust-suite` (`run_test_binaries.py`) | `0` | 760 units, 806 summaries; 11,070 passed, 0 failed, 25 ignored | `private/gate/rust-suite.log`, `private/gate/rust-suite/summary.json` |
| `gate_scope.py` — `probe-reevaluation_probe` | `0` | clean | `private/gate/probe-reevaluation_probe.log` |
| `gate_scope.py` — `probe-reevaluation_followup` | `0` | clean | `private/gate/probe-reevaluation_followup.log` |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | `0` | 652 / 652 Lean audits passed (Lean 4.35.0) | `private/gate-slot/20261213T065126Z-172444-lean.json` |
| `gate_slot.py build -- cargo clippy --target x86_64-pc-windows-gnu -p qcore-c-gateway --all-targets -- -D warnings` | `101` | Target `x86_64-pc-windows-gnu` not installed on host (`E0463: can't find crate for core`) | `private/gate-slot/20261213T065536Z-258521-build.json` |
| `llp64_fixture_scan.py crates/qcore-c-gateway/tests/link_member_premises.rs` | `0` | 0 counted, 0 found | stdout |
| `python3 scripts/apply_amendments.py docs/reports/fba-5-plain-unlink-member/integration-amendments.json --check` | `0` | valid; retires `LERI-PLAIN-UNLINK-MEMBER` | stdout |
| `python3 scripts/check_report_hygiene.py` | `0` | clean | stdout |
