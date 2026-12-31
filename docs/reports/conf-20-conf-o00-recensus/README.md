# CONF-20: O00's constructor-to-caller premise inventory, re-censused

Card CONF-20 discharges tracker **CONF-O00-RECENSUS** (conformance queue rank
15, row W07; [conformance reconciliation](../conformance-reconciliation/README.md)).
Base `ee7b6e8ae`. Card O00 ([remaining-o00](../remaining-o00/README.md))
listed 38 premises on one constructor-to-caller path (`cio_chunk_open` into
`flb_input_chunk_create`) and eleven blockers on 2026-09-07. Many cards have
worked on that path since, but nobody re-derived the inventory. This card
re-derives it at `ee7b6e8ae` and adds a test that holds the result to the
tree.

O00's `premises.json` is a frozen archive (evidence rule 21), so it is not
edited. The re-census is published beside it as
[`premises-recensus.json`](premises-recensus.json).

Nothing under `crates/*/src` or `compiler/src` changed. No verdict, contract,
lock or pinned expectation of another suite moved, and no Lean changed,
because nothing changed semantically. The one new suite adds its own verdict
lock: four `Unknown` cases, no rule citation needed.

## The classes

Each row now carries one of four classes. The definitions are in the JSON:

* **assumed**: a trusted declaration, inherited contract or computed
  unenforced premise that is in force at the premise's site. It is not
  derived from the C body.
* **checked**: established from the C body by a gateway rule on the
  byte-verbatim region, by a bounded source composition, or by a gated
  native observation. Each such row states its bound.
* **modeled**: stated in a declared vocabulary that some checker reads (a
  lifecycle or source-policy contract, or a contract-view relation), but not
  applied on the gateway route at this site and not checked against the body.
* **not_modeled**: nothing in force states it, or the gateway refuses the
  statement that carries it.

Result: **15 assumed, 8 checked, 3 modeled, 12 not modeled.** O00 recorded
15 assumed (2 of them inert), 4 checked_bounded and 19 not_modeled.

## Rows

| Row | O00 | Now | Blocker | Open tracker |
|---|---|---|---|---|
| R01 | assumed (inert) | assumed | B01 | - |
| R02 | assumed (inert) | assumed | B01 | - |
| R03 | not modeled | not modeled | B02 | FB-RETURN-LINKED-ELEMENT |
| R04 | assumed | assumed | - | MEMBER-CUSTODY-THROUGH-FORMAL-PARENT |
| R05 | assumed | assumed | - | CONTRACT-VIEW-UNENFORCED-PREMISES |
| R06 | assumed | assumed | - | CONTRACT-VIEW-UNENFORCED-PREMISES |
| R07 | assumed | assumed | - | CONTRACT-VIEW-UNENFORCED-PREMISES |
| R08 | assumed | modeled | - | CHUNK-LIFECYCLE-CLOSE-PATHS-UNCOVERED |
| R09 | assumed | assumed | - | - |
| R10 | not modeled | assumed | - | - |
| R11 | checked (bounded) | checked | - | - |
| R12 | assumed | assumed | - | - |
| R13 | not modeled | assumed | B03 | - (closed by W45-CONTAINER-CLAUSE-BODY-CHECK) |
| R14 | assumed | modeled | - | - |
| R15 | not modeled | not modeled | - | O00-CHUNK-BACKEND-CONSTRUCTORS (new) |
| R16 | not modeled | not modeled | B04 | O00-CHUNK-BACKEND-CONSTRUCTORS (new) |
| R17 | not modeled | not modeled | - | O00-CHUNK-BACKEND-CONSTRUCTORS (new) |
| R18 | assumed | not modeled | - | O00-CHUNK-BACKEND-CONSTRUCTORS (new) |
| R19 | not modeled | not modeled | B05 | W45-FB-BACKLOG-CIO-RESIDENCY-STATE |
| R20 | checked (bounded) | checked | - | - |
| R21 | not modeled | not modeled | - | W45-FB-BACKLOG-CIO-RESIDENCY-STATE |
| R22 | not modeled | not modeled | B06 | W45-FB-BACKLOG-CIO-RESIDENCY-STATE, W46-FLUENT-METADATA-CALLBACK-EFFECT |
| R23 | assumed | checked | - | - |
| R24 | checked (bounded) | checked | - | W45-FB-CIO-MAP-FAILED-STATE |
| R25 | assumed | checked | - | - |
| R26 | not modeled | not modeled | B07 | W45-FB-BACKLOG-CIO-RESIDENCY-STATE, W46-FLUENT-METADATA-CALLBACK-EFFECT |
| R27 | assumed | modeled | - | - |
| R28 | checked (bounded) | checked | - | - |
| R29 | assumed | assumed | - | CONTRACT-VIEW-UNENFORCED-PREMISES |
| R30 | not modeled | checked | B08 | - |
| R31 | not modeled | assumed | B03 | O00-CALLER-SUCCESS-EXIT-RESIDUALS (new) |
| R32 | not modeled | assumed | B09 | O00-CALLER-SUCCESS-EXIT-RESIDUALS (new) |
| R33 | not modeled | assumed | B10 | HASH-CONTRACTS-O |
| R34 | not modeled | assumed | - | MEMBER-CUSTODY-THROUGH-FORMAL-PARENT |
| R35 | not modeled | checked | - | - |
| R36 | not modeled | not modeled | B11 | CHUNK-LIFECYCLE-COMPOSITION-FIXTURE-BOUND |
| R37 | not modeled | not modeled | - | - (boundary of the source-contract route) |
| R38 | not modeled | not modeled | - | - (follows the rows above) |

Each row's basis, evidence and measured sites are in the JSON. Three kinds of
move need a word:

* **New declarations and rules (R10, R13, R30-R35).** Later cards declared
  `mk_list_add`, `msgpack_packer_init`, `flb_hash_table_add` and
  `flb_input_chunk_destroy`, admitted typed member stores and borrowed
  pointer-field actuals, and stopped refusing the `*err` scalar store.
  A newly declared premise is **assumed**. That is a trusted declaration, not
  a check of the C body.
* **Bounded compositions (R23, R25).** P04-COMPOSE-A's `cio_file_close`
  composition and the nested unmap composition check part of what O00
  assumed. Each row states what stays outside it: descriptor, mapping and
  backing deletion for R23, and the declaration's own nine requires for R25.
* **Vocabulary, not weakening (R08, R14, R18, R27).** O00 counted an unloaded
  v2 declaration or a backend selection as "assumed". This census uses
  "assumed" only for a premise in force at the site. R08, R14 and R27 are
  stated in lifecycle or source-policy contracts that checkers read but that
  are not applied here, so they read **modeled**. R18's backend call is
  refused as uncontracted, so it reads **not modeled**. No verdict moves with
  any of them.

## Blockers

| Blocker | Status | Closed by / open tracker |
|---|---|---|
| B01 constructor call rejected before its contract | **closed** | C02-P (`12103a8e4`). Probe O-A Safe; the call is admitted at the caller's line 206; production's first leaf comes after it. |
| B02 constructor publication into `st->chunks` | open | FB-RETURN-LINKED-ELEMENT |
| B03 `mk_list_add` undeclared | **closed** | W45-FB-RETRY-LIFETIME (`4c6495be1`). W45-CONTAINER-CLAUSE-BODY-CHECK (`48ea065ac`) checks an analysed body; still open is the caller's publication of `ic` (O00-CALLER-SUCCESS-EXIT-RESIDUALS). |
| B04 `ch->backend` published before `cio_file_open`'s failure arms | open | O00-CHUNK-BACKEND-CONSTRUCTORS (new) |
| B05 open without descriptor or mapping | open | W45-FB-BACKLOG-CIO-RESIDENCY-STATE |
| B06 caller tests only `ret == -1` | open | W45-FB-BACKLOG-CIO-RESIDENCY-STATE |
| B07 `cio_chunk_down` at the success exit | open | W45-FB-BACKLOG-CIO-RESIDENCY-STATE, W46-FLUENT-METADATA-CALLBACK-EFFECT |
| B08 `ic->chunk = chunk` | **closed** | O04-B08 (`2718e6f24`). Probe O-G Safe; admitted at line 235; no production leaf at `flb_input_chunk.c:2581`. |
| B09 `msgpack_packer_init` retains `ic` | open | Declared by CG22 (`56ce837d7`), but the production site still refuses. O00-CALLER-SUCCESS-EXIT-RESIDUALS (new). |
| B10 `flb_hash_table_add` publications | **closed** | HASH-CONTRACTS (`a312585fb`), at the literal-0 boundary. Retention is still unmodeled (HASH-CONTRACTS-O). |
| B11 lifecycle inventory over QCore, not the pinned C | open | CHUNK-LIFECYCLE-COMPOSITION-FIXTURE-BOUND. W43-CHUNK-SOURCE-PROFILE narrowed it, but neither function has a composition. |

## How the record is held to the tree

[`crates/qcore-c-gateway/tests/o00_premise_recensus.rs`](../../../crates/qcore-c-gateway/tests/o00_premise_recensus.rs)
has seven tests (Clang-dependent ones skip without Clang, as `neighbours.rs`
does):

* `the_recensus_is_o00s_inventory_with_a_derived_tally`: the rows are O00's
  38 in O00's order, with each premise's text, identity, status and origin
  verbatim. Every class is in the vocabulary, the published tally is
  recomputed, every closed blocker names its card and every open blocker
  names its tracker.
* `every_class_carries_its_ground`: a checked row states its bound or rests
  on an admitted site. An assumed or modeled row cites the text that states
  it. A not-modeled row names a tracker or its boundary.
* `every_cited_evidence_resolves_in_the_tree`: all 69 citations resolve,
  including each declaration with every quoted clause, each test function,
  rule, report and code string. A contract edit that drops a quoted clause
  fails here and forces a re-census.
* `every_tracker_is_open_or_registered_here`: every tracker named is an open
  follow-up, or is registered in this card's amendments.
* `every_gateway_site_measures_as_recorded`: 35 sites, 63 measurements. Each
  site's exact diagnostic list is reproduced on the O04 byte-verbatim regions
  (Fluent Bit `90a010910e`, digest-pinned) under each premise set it names,
  and both functions stay `Unknown`.
* `verdict_lock_matches`: both functions' whole diagnostic vectors under both
  premise sets
  ([lock](../../../crates/qcore-c-gateway/tests/locks/o00_premise_recensus.verdicts.lock)).
* `verdict_lock_helper_self_checks`: the shared helper's own check.

The two premise sets:

* **neighbours**: `neighbours.rs`'s production-plus-fixture set, copied, so
  that suite's pins stay its own.
* **production-lists**: the same set with `mk_list_add` and `mk_list_del`
  taken from the production intrusive-list module.

The measured vectors on the fixture:

* `cio_chunk_open`: 12 diagnostics under neighbours, 11 under
  production-lists.
* `flb_input_chunk_create`: 2 diagnostics under neighbours (the two
  log-callback refusals), 4 under production-lists. The extra two are the
  publication of `ic` at line 257 and its return at line 275.

Production verdicts were **not** re-measured. A full pinned run takes about
3 h 45 min, and the census does not need one. Production statements cite
[FB-CHUNK-LIFECYCLE-CONTRACTS](../fb-chunk-lifecycle-contracts/README.md)
(fluent-bit-system route, Fluent Bit `046accf6`, measured tree `b8470dedb`).
There, `flb_input_chunk_create` is Unknown on four success-exit leaves at
lines 2610, 2611 and 2632.

## What stays open

* B02, B04-B07, B09, B11 and the rows under them, each under the tracker in
  the tables above.
* W07's model and mechanized cells stay **absent**:
  * No checker composes a lifecycle model for either function (R36, B11).
  * The three modeled rows are applied on no route at this path's sites.
  * No Lean statement covers any of the 38 premises. The new test is a Rust
    record check, not a mechanized model.
* Two successors are registered:
  * **O00-CHUNK-BACKEND-CONSTRUCTORS** (B04, R15-R18): the undeclared
    `cio_file_open` and `cio_memfs_open` and the refusals they leave in the
    constructor.
  * **O00-CALLER-SUCCESS-EXIT-RESIDUALS** (B09, R31, R32): production's four
    success-exit leaves, and rule 12d's and rule 3's refusals under the
    production list declarations.

## Findings

1. **The fixture proxy understates the success exit.** `neighbours.rs`
   measures the caller with the borrowed-only fixture `mk_list_add`. With the
   production declaration (`resource_published`), the publication of `ic` is
   refused by rule 12d (`publication by mk_list_add of ic, which owns linked
   objects`), and `return ic` is refused by rule 3's return-of-published
   refusal. Neither set is Safe (the log-callback refusals stand), so no pin
   is wrong. But the zero-refusal reading of NEIGHBOURS' derived control does
   not carry over to the production list text. Recorded under
   O00-CALLER-SUCCESS-EXIT-RESIDUALS.
2. **The production `msgpack_packer_init` cannot be measured on the O04
   fixture.** The reduced prelude declares its callback as `void *`, so the
   production `fnptr` declaration is withdrawn
   (`abi-parameter-type-disagreement`). The production-lists set therefore
   keeps the fixture declaration for it. This is a fixture limit, and it is
   recorded in the test's doc comment.
3. **O04-ARMS-O's title is historical.** It still says "discharged ... on
   PRODUCTION in wave 20". The latest production record (`046accf6`) has the
   function Unknown on four leaves, as [STATUS](../../STATUS.md) says. The
   entry's body records later movement. This is not re-registered.

## Row edits for the integrator

These edits are outside the amendments schema and are not applied here. They
go in `docs/reviews/r0_3/acceptance_matrix.json` requirement **W07** and
`docs/reviews/r0_3/acceptance.json` `open_followups`.

* `entry_points`: append
  `docs/reports/conf-20-conf-o00-recensus/premises-recensus.json (38-row re-census at ee7b6e8ae)`.
* `support.model.note`. Old:
  `the chunk-lifecycle obligation inventory is derived over a QCore SourceProgram, not over this C (O00-B11).`
  New:
  `absent, re-stated from the CONF-20 re-census (ee7b6e8ae): 3 of 38 premises are modeled (R08 close effects, R14 unlink entry conditions, R27 counter requires), each in a lifecycle or source-policy contract applied on no route at this path's sites; no lifecycle composition exists for cio_chunk_open or flb_input_chunk_create (R36, O00-B11 narrowed by W43-CHUNK-SOURCE-PROFILE, CHUNK-LIFECYCLE-COMPOSITION-FIXTURE-BOUND).`
* `support.mechanized`: keep `"status": "absent"` and add `note`:
  `absent, re-stated from the CONF-20 re-census: no Lean statement covers any of the 38 premises; the re-census is held to the tree by a Rust record test (crates/qcore-c-gateway/tests/o00_premise_recensus.rs), not a mechanized model.`
* `support.observation.test_stage`: append
  `, cargo test -p qcore-c-gateway --test o00_premise_recensus`.
* `remaining_boundary`. Old first sentence:
  `The 38-row premise inventory (docs/reports/remaining-o00/premises.json) has not been re-censused since 2026-09-07, although individual blockers were addressed by later cards (CONF-O00-RECENSUS).`
  New:
  `CONF-20 re-censused the 38-row inventory at ee7b6e8ae (docs/reports/conf-20-conf-o00-recensus/premises-recensus.json: 15 assumed, 8 checked, 3 modeled, 12 not modeled; B01, B03, B08, B10 closed; B02, B04-B07, B09, B11 open under named trackers, two new: O00-CHUNK-BACKEND-CONSTRUCTORS, O00-CALLER-SUCCESS-EXIT-RESIDUALS).`
  Replace the last sentence `No mechanized premise inventory exists.` with
  `The re-census is a test-held record, not a mechanized inventory.`
* `acceptance.json` `open_followups`: remove the rank-15 entry
  `"area": "CONF-O00-RECENSUS"`.

## Files

* `docs/reports/conf-20-conf-o00-recensus/premises-recensus.json`: the
  re-census.
* `docs/reports/conf-20-conf-o00-recensus/README.md` and
  `integration-amendments.json`: this report, which retires
  CONF-O00-RECENSUS and registers the two successors.
* `crates/qcore-c-gateway/tests/o00_premise_recensus.rs` (new): the record
  test.
* `crates/qcore-c-gateway/tests/locks/o00_premise_recensus.verdicts.lock`
  (new): synced by `scripts/gateway_verdicts.py sync`.
* `docs/reports/INDEX.md`: regenerated.

Files likely to conflict: `docs/reports/INDEX.md` (generated). If a card
edits a contract clause or renames a test this census cites, its own run of
this suite fails until the row is re-classed, by design.

## Gate

Scoped card gate at `64695626f` (base `ee7b6e8ae`), through
`private/toolchain/env.sh`; logs are under this worktree's `private/gate/`.

| Step | Command | Exit | Counts |
|---|---|---|---|
| plan | `scripts/gate_scope.py --base ee7b6e8ae` | 0 | 12 rust-suite test targets, lean none, provider gate no |
| submodules | `git submodule status --recursive` | 0 | 1 submodule |
| fmt | `cargo fmt --all -- --check` | 0 | - |
| clippy (5 packages) | `cargo clippy -p <crate> --test <targets> -- -D warnings` | 0 | qcore-audit, qcore-c-gateway, qcore-compiler, qcore-verification, quirin-audit-plugin-measure |
| python | `python3 -m unittest discover -s scripts/tests` | 0 | 938 tests, 0 skipped |
| rust-suite | `scripts/run_test_binaries.py --targets <12>` | 0 | 12 units, 71 passed, 0 failed, 0 ignored |
| gate | `gate_scope.py` | 0 | 9 steps passed |
| Windows clippy | `cargo clippy -p qcore-c-gateway --test o00_premise_recensus --target x86_64-pc-windows-msvc -- -D warnings` (build slot) | 0 | `private/win-clippy.log` |
| amendments | `scripts/apply_amendments.py integration-amendments.json --check` | 0 | - |
| hygiene | `scripts/check_report_hygiene.py` | 0 | - |
| LLP64 scan | `llp64_fixture_scan.py --stdin` over the test and the JSON | 0 | 0 counted, 0 found (no C fixture added) |
| lock sync | `scripts/gateway_verdicts.py sync --suite o00_premise_recensus` | 0 | 4 cases written, all `Unknown` |

No Lean step was planned (no `proof/` change), so no Lean audit was run.
