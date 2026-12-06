# R130-CFL-ARENA-EXT

USER DECISION 2026-12-06: "We need to cover the contracts of CFL as much as
we can hold the information of their custody. if there's lack of capability
to handle them. we can extend the capability of custody." This card is batch
r130's R130-CFL-ARENA-EXT (it supersedes R130-CFL-ARENA, whose first run
stopped before implementing). Base `9e1ef771a`; contracts pinned at Fluent
Bit `1a9b0d532ff372562f215e69d83555599bbaa06e`.

## Increment

**R130-CFL-ARENA-EXT** (USER DECISION 2026-12-06; gateway rule 111; [report](../../reports/r130-cfl-arena-custody/README.md)). Contract spec C04.3.7 adds the result mode `resource_return_owned_unless(p, n)`: a fresh object the caller owns when the argument at `p` is NULL, a block the arena `p` designates keeps otherwise. The loader admits it only on a depth-one pointer `p`, a `ptr<mut, u8>` result and borrowed parameters, beside literal premises and revision markers, and installs it in its own table (`qcore_schemas::owned_unless`), never the function map. The gateway reading is one module, `legacy_owned_unless.rs`: a whole-statement call or whole-call return is lowered under the heap arm's `Owned` contract, a null constant or definitely-null binding decides the heap arm, a tracked non-null identity the arena arm, and anything else keeps both; a release, a hand-off and a return are sound on both arms, a live result owes nothing on the decided arena arm and is refused undecided, the arena's end kills the decided arena arm's block and refuses otherwise, every accusation on a result with the arena arm in force is published as Unknown, and no summary hands such a result on. Lean `QCore.OwnedUnlessResult` (17 audited theorems). `quirin-provider-cfl:cfl/cfl_arena_constructors.qv` declares nine CFL arena constructors (the bool, int64, uint64, double, null variants, the string_s and bytes variants under `referenced = 0`, the kvlist and array); `cfl_variant_create_from_array_in` and `_kvlist_in` stay omitted (a hand-off keyed on result nullness). Pinned at `1a9b0d532` (70 pinned, 0 flexible, insertions only); in force at `66910c10`, `046accf6` and `6d12f29c` (two pinned there with `--function`). Behaviour parity, base versus card binary on the standard `current` route: at `046accf6` (the three CFL units, the only callers) and at `1a9b0d532` (eight calling units) exactly two rows move, `cfl_array_create` and `cfl_kvlist_create` Unknown → Safe (literal-NULL heap-arm callers, as predicted); no unit verdict moves.

## What changed

**The mode.** `resource_return_owned_unless(p, n)` (contract spec
[C04.3.7](../../QCORE_CONTRACT_SPEC_r0_3.md#c0437-owned-unless-results),
gateway [rule 111](../../agents/gateway.md#constraint-111)): a fresh object
the caller owns when the argument at `p` is NULL (the heap arm), otherwise a
fresh block the object `p` designates keeps (the arena arm). The first run's
finding stands: no v1 mode states both arms (C04.4.3, C04.14.1, C04.21,
C04.18, C04.16 and C04.5 were each checked; `resource_return_interior` would
accuse a legitimate `cfl_variant_destroy` of an arena variant, and
`resource_return_borrowed_from` is ended by every arena mutation, against
C04.3.4 rule 6).

- **Loader** (`crates/qcore-contract/src/contract_loader.rs`, `OWNED_UNLESS`).
  Total-or-reject placement: `p` is a depth-one pointer, the result
  `ptr<mut, u8>`, every parameter `resource_borrowed`, the result heap-kinded,
  and nothing beside it but literal-argument premises and revision markers.
  The declaration goes to its own table
  (`qcore_schemas::owned_unless::OwnedUnlessContract`: the selecting position
  and the heap arm's `Owned { n }` contract), never the function map, so every
  consumer that does not read it sees an uncontracted callee.
- **Environment** (`crates/qcore-schemas/src/contract.rs`). The table is
  serialized only when non-empty, joins the name-keyed hash and `holds_name`,
  travels with `carry_side_declarations` (so `LOADER-ABI` withdrawal of another
  name keeps it), leaves with `withdraw_declaration`, and makes the name an
  interface no inference replaces (`has_guarded_interface`).
- **Gateway** (`crates/qcore-c-gateway/src/legacy_owned_unless.rs`, the whole
  semantics in one module; hooks listed in rule 111). The declaration is
  compared with each unit's C declaration (`legacy_declared_abi.rs`), a
  literal premise restricts it (`legacy_literal_premise.rs`), and its minted
  name is reserved (`legacy_reserved_spelling.rs`) and read back by the
  verdict dependency recorder (`contract_dependencies.rs`). A whole-statement
  call or whole-call return is lowered under the heap arm's contract; the
  selecting actual's binding before the call picks the arms; the transfer
  records the produced site's arms; leaks, the arena's end, accusations and
  summaries are read as the rule states.
- **Lean** (`proof/QCore/OwnedUnlessResult.lean`, `proof/AuditOwnedUnlessResult.lean`,
  17 audited theorems, no `sorry`, no axiom of the project).

**How the arms are decided.**

| Selecting actual at the call | Arms | Live at an exit | Accusations |
|---|---|---|---|
| A null pointer constant (`NULL`, `0`, `((void *)0)`) | heap | leak (`Unsafe`) | ordinary |
| A name bound to the null constant | heap | leak (`Unsafe`) | ordinary |
| A tracked non-null identity (an owned result, an `Owned { nonnull }` formal) | arena | nothing owed | published as `Unknown` |
| Anything else (a formal under no contract, a member `->arena`, an unknown) | both | `Unknown` | published as `Unknown` |

A member path such as `kvlist->arena` is decided only when rule O04-B08's
aggregate null test admits it (a tracked aggregate base); the probe's seven
`cm_logs.c` calls test `kvlist->arena` of an untracked base, so they keep both
arms.

**Per operation, on the arms in force.**

- *Release* through the landed `cfl_variant_destroy`, `cfl_kvlist_destroy`,
  `cfl_array_destroy` (unchanged): admitted once on every arm (the heap arm
  discharges, the arena arm returns the block). A second release or a use
  after release is `Unsafe` only on the decided heap arm.
- *Store into a parent* (`cfl_kvlist_insert`, `cfl_array_append`,
  `resource_on_return(eq, 0, resource_consumed(value, nullable))`): admitted on
  every arm. On the heap arm the parent owns the result; on the arena arm the
  insert succeeds only into a container of the same arena (CFL refuses an
  arena mismatch with `-1`, `cfl_kvlist.c:449-451`, `cfl_array.c:192-194`), so the block stays the
  arena's either way. `ne 0` leaves it the caller's on both arms.
- *Return*: an escape, admitted; no summary is inferred from it.
- *`cfl_arena_destroy`*: when the arena's tracked identity leaves the body's
  custody while the result is live, the decided arena arm's block is dead (a
  later use or release is refused); otherwise the node is refused.

**Value retention.** `_string_s_in` and `_bytes_in` store the caller's
`value` when `referenced` is non-zero. The extension does not add a guarded
retention (C04.14.1 admits no `!=`, and the result-holder retention of
C04.14.2 is unconditional). Both are declared under
`resource_literal_argument(referenced, 0)`, the copying arm, as the landed
`cfl_kvlist_insert_bytes` is; every other call site stays undeclared.

## Declarations

`quirin-provider-cfl:cfl/cfl_arena_constructors.qv` (new, flat: every
function is defined in `lib/cfl/src/`). Each is
`resource_return_owned_unless(arena, nullable)` with every parameter
borrowed.

| Function | Body (`1a9b0d532`) | Note |
|---|---|---|
| `cfl_variant_create_from_bool_in` | `cfl_variant.c:497-508` | |
| `cfl_variant_create_from_int64_in` | `cfl_variant.c:510-521` | |
| `cfl_variant_create_from_uint64_in` | `cfl_variant.c:523-534` | |
| `cfl_variant_create_from_double_in` | `cfl_variant.c:536-547` | |
| `cfl_variant_create_from_null_in` | `cfl_variant.c:549-558` | |
| `cfl_variant_create_from_string_s_in` | `cfl_variant.c:437-473` | `referenced = 0` premise |
| `cfl_variant_create_from_bytes_in` | `cfl_variant.c:484-495` | `referenced = 0` premise |
| `cfl_kvlist_create_in` | `cfl_kvlist.c:94-116` | |
| `cfl_array_create_in` | `cfl_array.c:34-86` | |

## Omissions

| Function | Reason |
|---|---|
| `cfl_variant_create_from_array_in` (`cfl_variant.c:573-592`), `cfl_variant_create_from_kvlist_in` (`:594-613`) | They also hand the caller's container to the result exactly when the result is non-NULL (`cfl_container_claim_*`); a NULL result leaves it the caller's. v1 has no disposition keyed on a pointer result's nullness (C04.13), the reason their non-arena pair is undeclared (CFL-RESULT-NULLNESS-HANDOFF). The transfer is the same on both arms, so it is not the arena split that blocks them. |
| The `referenced != 0` arm of `_string_s_in` and `_bytes_in` | A retention guarded by a non-zero test; stated by no clause. |

## Call sites

[scripts/probe.sh](scripts/probe.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt). At `1a9b0d532`, 70
calls in `src/` and `plugins/` (bool 6/5, double 6/5, null 6/5, bytes 7/5,
kvlist 7/4, array 6/4, string_s 6/5, int64 5/5, uint64 5/5; the omitted
array_in 6/4, kvlist_in 10/4); none passes a literal NULL arena; seven in
`cm_logs.c` sit under `kvlist->arena != NULL`. At `046accf6` none: only the
CFL library's own units call them (`cfl_kvlist.c`, `cfl_array.c`,
`cfl_variant.c`), two with a literal NULL (`cfl_kvlist_create`,
`cfl_array_create`). Each is a real function with one definition and a
plain prototype; none was already declared.

## Behaviour parity

**Routes run.** The standard `quirin-audit current` route, base binary
(`git archive 9e1ef771a`, its own target, sha256 `4a4a74e6…`) against the
card's (`c7ed089a1`, sha256 `373a05ee…`), each on its own tree's contracts,
over restricted compile databases holding the calling units only (one
configuration each; the whole database stalls on this host,
FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT). Script [scripts/parity.sh](scripts/parity.sh);
comparison [scripts/compare.py](scripts/compare.py); inputs and digests
[run/parity-runs.json](run/parity-runs.json); selections
[run/selection-046accf6.json](run/selection-046accf6.json) and
[run/selection-1a9b0d532.json](run/selection-1a9b0d532.json). Every run
exited 0.

| Revision | Units | Unit verdicts moved | Function rows (base → tip) | Moved rows |
|---|---|---|---|---|
| `046accf6` (the brief's route) | `lib/cfl/src/cfl_kvlist.c`, `cfl_array.c`, `cfl_variant.c` (the only callers there) | 0 of 3 | Safe 12 → 14, Unknown 83 → 81 | 2 ([run/parity-046accf6.json](run/parity-046accf6.json)) |
| `1a9b0d532` (supplementary, the pin revision) | the same three plus `flb_mp.c`, `flb_opentelemetry_logs_proto.c`, `flb_opentelemetry_logs_json.c`, `fts_values.c`, `cm_logs.c` | 0 of 8 | Safe 48 → 50, Unknown 280 → 278, Unsafe 2 → 2 | 2 ([run/parity-1a9b0d532.json](run/parity-1a9b0d532.json)) |

The moved rows, the same two on both revisions:

- `cfl_array_create` (`cfl_array.c`) Unknown → Safe: its body is
  `return cfl_array_create_in(NULL, slot_count);`, the decided heap arm, so
  the body now establishes its declared `resource_return_owned(nullable)`.
- `cfl_kvlist_create` (`cfl_kvlist.c`) Unknown → Safe: the same with
  `cfl_kvlist_create_in(NULL)`.

Each is a direct caller of a newly declared function. No other row moved, no
row moved to Unsafe, and no unit was unmatched. The predicted moves (the two
literal-NULL callers) are exactly the measured ones.

**What the other callers show.** The wrappers that return an undecided result
(`otel_cfl_uint`, `otel_cfl_kvlist_create`, `mp_variant_to_cfl` at
`1a9b0d532`) now read the call and stay Unknown on the gateway's existing
refusal of a possibly-null result returned under the function's own
non-null reading. Calls whose arena actual is a member of an untracked
aggregate (`list->arena`, `builder->arena`) or whose other actual is a
refused read (`object->via.boolean`) keep the classifier's refusal of the
actual, which still reads "call to uncontracted function" because the
heap-reading reclassification refuses the same actual.

**Routes not run.** The fluent-bit-system route (stalls on this host; no
system unit calls a candidate) and `measure --declared` (cannot run here).
The provider and root corpus tests run in the scoped gate.

## Pin and provider checks

- `quirin-audit pin --source-root <1a9b0d532 checkout> --crate
  quirin-provider-cfl`: exit 0, 70 pinned, 0 flexible; the 9 entries were
  added, no existing entry changed.
- `providers/contracts.py sync` first refused (the inventory probe did not
  know the new table, then the lock lacked the new declarations); after the
  readers learned `owned_unless` and the pin, `sync` and `check` exit 0.
  `contract-inventory.lock` records `cfl/cfl_arena_constructors.qv` with 9
  declarations, 40 clauses, table `owned_unless`; the module is in the
  crate's resource view.
- Live revisions (USER DECISION 2026-12-05). `pin --check` found 7 of the 9
  in force through the `1a9b0d532` identity at `66910c10`, `046accf6` and
  `6d12f29c`, and `cfl_array_create_in`, `cfl_kvlist_create_in` not in force
  (source changed). Their bodies there call `cfl_arena_malloc` /
  `cfl_arena_calloc` (`cfl_arena.c:279-347`, `:354-371` at `046accf6`) where
  `1a9b0d532` calls `cfl_arena_alloc_object` / `cfl_arena_calloc_object`: the
  same arena-kept block (a chunk the arena owns), the same heap arm, and the
  same destructors leaving arena memory to the arena. Custody is unchanged, so
  both were pinned there with `--function` (the lock diff stays insertions
  only, 319 lines). Final `--check` (exit 1, "not recorded" lines only):

  | Revision | This card's 9 | Crate-wide line |
  |---|---|---|
  | `66910c10` | 7 through `1a9b0d532`, 2 recorded, 0 not in force | 44 recorded, 26 via another, 0 not in force, 0 stale |
  | `046accf6` | 7 through `1a9b0d532`, 2 recorded, 0 not in force | 46 recorded, 24 via another, 0 not in force, 0 stale |
  | `6d12f29c` | 7 through `1a9b0d532`, 2 recorded, 0 not in force | 2 recorded, 68 via another, 0 not in force, 0 stale |

- Registered by hand in `providers/quirin-provider-cfl/src/lib.rs`
  (`CONTRACTS`, sorted) and `cycle19-resource-contracts.json` (end of the cfl
  group). No host path under `providers/`.

## Files likely to conflict

- `crates/qcore-schemas/src/contract.rs`, `crates/qcore-contract/src/contract_loader.rs`,
  `crates/qcore-c-gateway/src/legacy_c.rs`, `legacy_transfer.rs`,
  `contract_dependencies.rs`, `legacy_reserved_spelling.rs` (prefix array
  length): any other card adding a side table, a minted prefix or a
  statement fallback. Keep every card's entry; the prefix array's length is
  the count.
- Rule number 111 and `docs/agents/gateway.md`, `docs/agents/README.md`:
  R130-INSTANCE-SLOTS may also take 111; renumber one and rerun
  `scripts/gen_rule_docs.py`.
- `proof/QCore.lean` (rerun `scripts/gen_lean_roots.py`).
- `providers/quirin-provider-cfl/*` locks, `src/lib.rs`,
  `cycle19-resource-contracts.json`, `providers/contract-load-path.json`:
  rerun pin and sync, keep every line.
- `docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md` row #43;
  `docs/reports/INDEX.md` (regenerate).

## Mapping onto an allocator trait (coordination with R130-INSTANCE-SLOTS)

The two arms are two implementations of one allocator interface selected by
the allocator argument: `heap` (a fresh caller-owned object, released by the
family's destructor) and `arena(A)` (a block `A` keeps, recycled by the
destructor, dead at `A`'s end). In the gateway the selection is one value,
`legacy_owned_unless::Arm` (which implementations may be in force, and the
allocator's identity), built in one place (`after_call`, from the argument's
binding); every other hook reads only `Arm`. A declared interface binding
(the DI-style mechanism R130-INSTANCE-SLOTS designs) could construct `Arm`
from a registered implementation in place of `after_call`'s reading, with
`resource_return_owned_unless` becoming the interface's result clause and
the two arms its two implementations. Nothing here chooses that mechanism's
design: the mode needs no registration, and its semantics do not depend on
how an implementation would be bound.

## Follow-ups

- **Body check of an owned-unless declaration.** No route validates the
  declaration against its C body in the defining unit (`lib/cfl/src/*.c`);
  the declaration is a trusted assumption (C04.4.4), audited by hand.
- **`cfl_variant_create_from_array_in` / `_kvlist_in`** with
  CFL-RESULT-NULLNESS-HANDOFF; **`cfl_variant_create_from_string_in`** (the
  copying wrapper, `cfl_variant.c:475-482`) is declarable with this mode and
  was not a candidate.
- **The retaining arm** (`referenced != 0`): a guarded result-holder
  retention.
- **Member-path arena decisions** for an untracked aggregate base
  (`kvlist->arena != NULL` in `cm_logs.c`), and **member actuals**
  (`list->arena`, `builder->arena`): the classifier refuses such an actual
  under every contract, so most CFL callers keep a refusal; reading them is a
  separate access-path card.
- **Refusal attribution.** When the heap-reading reclassification refuses an
  actual, the node keeps the classifier's first text, "call to uncontracted
  function `F`", although `F` is declared; publishing the reclassified
  refusal instead is presentation only (the verdict is Unknown either way).
- **`cfl/cfl_constructors.qv`'s omission comment** still names the six
  `*_in` constructors as omitted; the comment is left (no landed module is
  changed) and is superseded by this module.

## Gate

Every command ran through `private/toolchain/env.sh`; builds, tests and runs
through `scripts/gate_slot.py`. Logs are under the worktree's
`private/gate/` (the scoped gate, `gate.json`) and `private/arena/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 9e1ef771a --out private/gate` on `c7ed089a1` | 1 | 17 steps. Submodules, fmt, Clippy, both reevaluation probes 0; Lean 0 (583 audits, all: a proof root changed); Python 0 (861 tests); provider package build, verify-all, verify 0; provider workspace tests 0 (190 passed, 0 failed, 1 ignored, 6,454 s); provider fmt, Clippy 0. **Rust suite 101**: 733 units, 10,815 passed, **1 failed**, 25 ignored (1,020 s) |
| The failure | | `qcore-compiler::test::contract_loader::production_contracts_preserve_the_previous_resource_modes` unwrapped a function-map contract for every declared name, and an owned-unless declaration has none. Fixed in `d012ea72f` (the test skips the owned-unless table, as it skips the retaining one) |
| Rerun of the failed binary and the root corpus test with the gate's link config (`cargo test $(scripts/test_link_config.py) -p qcore-compiler --test contract_loader --test qcore_contract_corpus`, rust-suite slot) on `d012ea72f` | 0 | 11 + 6 passed, 0 failed |
| `cargo test -p qcore-c-gateway --lib owned_unless` (the card's unit pins) | 0 | 12 passed |
| Windows-target Clippy (`CARGO_TARGET_DIR=private/win-target cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings`) on the change tree | 0 | |
| LLP64 scan (`git diff --name-only 9e1ef771a...HEAD -- '*tests*'` into `llp64_fixture_scan.py --stdin`) | 0 | 0 counted, 9 files |
| `quirin-audit pin --crate quirin-provider-cfl` at `1a9b0d532` | 0 | 70 pinned, 0 flexible, 9 added |
| `quirin-audit pin --function` (two functions × three revisions) | 0 × 6 | |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | "not recorded" lines only; 0 not in force, 0 stale |
| `providers/contracts.py sync` / `check` (final) | 0 / 0 | |
| `lean QCore/OwnedUnlessResult.lean` (standalone, before the gate) | 0 | no warning, no `sorry` |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py`, `scripts/build_docs_index.py` | 0 / 0 | 10 index files written |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | rule 111 rendered and the Lean root regenerated in `c7ed089a1`; no later change |

The rest of the scoped gate was not rerun after the one-test fix; the fix
touches only that test file.
