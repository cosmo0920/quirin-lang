# R131-INTEGRATION: integration decisions for batch r131

This page records what the integrator changed while assembling
`integrate/r131`, beyond merging the cards. The landing gate record is added
when the batch lands.

## Contents

On main `1f8a9209b`, seven cards: queue rows
#47–#51 of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md)
and the two cards held over from r130 (USER DECISIONS 2026-12-06):

- [R131-47](../missing-contracts-47-libc-pthread/README.md): records only. All
  ten POSIX mutex and thread candidates are omitted fail-closed: six in-place
  lifecycle calls need a kind and a member storage class, trylock,
  `pthread_cond_broadcast` and `pthread_create` stay undeclared under C04.10,
  and `pthread_exit` cannot be declared. It registers
  LIBC-PTHREAD-TRYLOCK-CUSTODY and appends to three existing follow-ups;
- [R131-48](../missing-contracts-48-libc-stdio/README.md): `fputs`, `fputc`,
  `unlinkat` and `realpath` (only its NULL-literal arm) in
  `libc/stream_path_helpers.qv`. Six are omitted fail-closed: `fgets`,
  `readdir`, `fscanf`, `strtok`, `getaddrinfo`, `freeaddrinfo`;
- [R131-49](../missing-contracts-49-json-utils/README.md): seven functions in
  `fluent_bit/pack_json_utils.qv`. `flb_utils_url_split` is the first
  return-code disposition with more than one conditional out slot.
  `flb_utils_set_plugin_string_property` is omitted (slot replacement);
- [R131-50](../missing-contracts-50-aws/README.md): all nine row-50 AWS
  helpers in `fluent_bit/aws/aws_generator_locks_compress.qv`, none omitted;
- [R131-51](../missing-contracts-51-sched-proxy-hs/README.md): five functions
  in `fluent_bit/sched_proxy_hs.qv` and `fluent_bit/tls/sched_proxy_hs.qv`.
  Three are omitted: `flb_sched_timer_cb_create`, `flb_hs_register_endpoint`
  and `flb_upstream_get_config_map`;
- [R131-CONST-REFINES-MUT](../r131-const-refines-mut/README.md): built-in
  type targets for custody traits, the closed refinement prelude
  (`RefinesView`, one witnessed impl), enabling with `quant #use` / `quant
  #via`, and the view-relation wiring (contract spec C04.23.6 and C04.23.7,
  gateway rule **113**, new diagnostics QT017 and QT018, Lean
  `QCore.ViewRefinement`). Its projection is `cio_chunk_is_locked` under
  `#view_of chunkio/lock_state.qv`; `lock_state.qv` keeps its `const`;
- [R131-INSTANCE-CONSTRUCTORS](../r131-instance-constructors/README.md):
  `flb_custom_new` declared through `InstanceRegistry`, and `flb_input_new`
  converted from `resource_review_pending` to the trait form (USER DECISION
  2026-12-06). It applies the option-A edits (USER DECISION 2026-12-07):
  `PUBLISHED` gains `fluent_bit/instance_registry.qv`, and the include test
  admits a same-crate include of a published module.

USER DECISION 2026-12-04: the queue is worked five rows per batch, merged onto
one tip and evaluated by one full gate on that tip. No card ran the full gate.

## Decisions

- **Merges.** The only conflicts were in the report index, which was
  regenerated, and in `cycle19-resource-contracts.json`, where each card's
  module lines were kept. Queue rows took whichever side changed each row;
  no row changed on both sides. The pin locks, each crate's `src/lib.rs`
  and the Rust, Lean and spec files of the two vocabulary cards merged
  without conflict.
- **Matching rule (R131-CONST-REFINES-MUT).** The brief and the old "Matching
  rule" bullet in C04.23.6 said "exactly one enabled lawful impl … two enabled
  impls refused". Hard requirement 4 in the same section says relation traits
  are propositional and admitted on at least one lawful derivation. The card
  reads them together:
  - an exact duplicate prelude impl is a malformed prelude (QT005);
  - two distinct impls that overlap are two derivations of one proposition,
    and are admitted.

  The integrator keeps this reading, because requirement 4 is the
  user-confirmed design. The prelude has one impl, so nothing depends on it
  yet. It is listed under open decisions below.
- **`flb_aws_client_generator` (R131-50).** It returns the address of a
  file-static object, stores nothing and reads no thread-local state, so it is
  declared with no custody result (the `getenv` precedent). The brief's
  "TLS/global pointers" omission class is read as covering stored caller data
  and thread-local getters, not a constant address. The declaration is kept.
- **Rebase onto main.** The batch was first assembled on `79563be2f`. Main
  then moved three times: to `4653b67cf` (five audit commits), to `fdb042981`
  (`716223020` task-route contracts in `task_users.qv`; `fdb042981` released
  binding correlation) and to `1f8a9209b` (`flb_output_dispatch_create`
  custody contract). At the user's request (2026-12-07) the batch was
  rebased with `--rebase-merges` instead of merging main in. Each card merge
  kept its original conflict resolution. Main's commits and r131 overlap
  only on `proof/QCore.lean` (separate import lines) and the two fluent-bit
  locks, which merged without conflict. `contracts.py check` and
  `quirin-audit views --check` exit 0 on the rebased tip. After each rebase the
  new tip differed from the previous tip by exactly main's own diff, line
  for line (last: `e43059606` against `a96fa2167`).
- **Withheld branch.** R131-INSTANCE-CONSTRUCTORS confirms that
  `r130-flb-new-pending-withheld` (`f7bd1a709`) is fully superseded on main in
  the trait form. That branch and `worktree-agent-a1a0851f2d70fe75a` (the
  r130 const-refines-mut docs, resumed here) are deleted after landing.
- **Pin locks.** Totals against main:

  | Crate | Entries |
  |---|---|
  | `quirin-provider-fluent-bit` | 422 → 444 (+7 R131-49, +9 R131-50, +5 R131-51, +1 `flb_custom_new`; `flb_input_new` re-recorded) |
  | `quirin-provider-libc` | 190 → 194 (+4 R131-48, all flexible) |
  | `qcore-provider-chunkio` | 49 → 50 (+1 `cio_chunk_is_locked`) |

  R131-INSTANCE-CONSTRUCTORS voided `flb_input_new`'s identity at the
  `90978ac6` export, because the contract text changed. That export is not a
  live revision and is not prepared on this host, so the identity is not
  re-recorded.
- **Generated files.** `providers/contracts.py sync` on the merged tree
  changed nothing, and `contracts.py check` exits 0. `quirin-audit views
  --check` exits 0: 79 multi-module functions and 83 checked relations, up
  from 78 and 82 (+1 R131-CONST-REFINES-MUT). The report index was
  regenerated.
- **Hand-maintained lists.** `cycle19-resource-contracts.json` goes from 140
  to 145 modules. `input_instance.qv` switches to the reference form
  (option A).
- **Lean.** r131 adds one audit (`proof/AuditViewRefinement.lean`): 585 to
  586 on main `1f8a9209b` (`fdb042981` added
  `proof/AuditReleasedBindingCorrelation.lean`). The landing regenerates the
  acceptance matrix. `instance_registry_impls_resolve`
  covers the input and custom impls.
- **Scoped gates.**
  - R131-48's first run failed four steps because its worktree had no
    libevent submodule. After initialising it, the four steps were rerun on
    the same tree and exited 0.
  - R131-INSTANCE-CONSTRUCTORS's run failed one root test
    (`contract_inherit_adoption`), which still asserted that fluent-bit
    publishes nothing. It was fixed in `1e57deefe`, and only the four affected
    binaries were rerun.

  The full gates on the batch are the evidence. They are listed under
  **Landing gate**.
- **Landing gate.** Each full gate below ran `gate_scope.py --full --landing`.
  - On `f99b549c8` (base `79563be2f`): 13 of 14 steps exit 0. Python failed
    only the two committed-matrix counts, which `build_matrix.py` regenerated.
  - On `2e93b07ce` (base `4653b67cf`): all 14 steps exit 0. Rust: 10856
    passed, 0 failed. Provider tests: 190 passed, 1 ignored. Python: 861.
    Lean: 585 audits.
  - The gates on `a96fa2167` (base `fdb042981`) and `e43059606` (base
    `1f8a9209b`) were stopped before they finished. The first stopped
    because main moved again. The second was stopped by USER DECISION
    2026-12-08, and the user then asked to land ("Land r131 now").
  - No full gate ran on the landed tree, and main's commits from
    `716223020` to `1f8a9209b` were never gated together with r131.
  - Landing: the user merged `e43059606` into main as `484a06c01`. Main
    then gained `83e0c6719` (counted-users). This record follows on that
    commit, where `check_lean_audits.py` passes 587 audits.
  - Checks on the landed tree: `contracts.py check`, `quirin-audit views
    --check` and `check_lean_audits.py` (586 audits) exit 0. The Python
    suite was rerun on the records commit.

## Parity

- **R131-CONST-REFINES-MUT:** `current` at `046accf6` over R130-CIO-MODELS's
  four units moves no verdict (67 Safe / 94 Unknown / 4 not projected on each
  side). The two R130-CIO-MODELS referring tests pass on both sides.
  `input_chunk_get` stays Unknown; only reason counters move.
- **R131-INSTANCE-CONSTRUCTORS:** `current` at `046accf6` over 16 files and
  26 configurations. All 26 unit verdicts are identical. Of 677 function rows,
  one function moves in both configurations: `src/flb_lib.c` `flb_input`,
  Pending → Unknown (`retention-undecided`). R130 predicted it: its call to
  `flb_input_new` is no longer held for review, and the owner is a member
  path. Review holds drop from 16 held functions to 7.
- **Row cards:** each predicted `route system` / `none`. Neither the system
  route nor opt-in `current` was run on the batch.

## Live-revision checks on the merged tip

`quirin-audit pin --check` (logs in the integrator's `private/r131/`):

| Revision | fluent-bit not in force | libc | cfl | ctraces | cmetrics | chunkio | librdkafka |
|---|---|---|---|---|---|---|---|
| `66910c10` | 17 | 0 | 0 | 3 | 0 | 0 | 0 |
| `046accf6` | 16 | 0 | 0 | 0 | 0 | 0 | 0 |
| `6d12f29c` | 16 | 0 | 0 | 0 | 0 | 0 | 0 |

- libc exits 0 at every revision. Every other crate exits 1, and every line it
  lists is "not recorded" or one of the entries already out of force at r130.
  None is stale. The counts are the same as r130's.
- None of the 28 functions this batch declares or re-declares is out of force
  at any live revision:
  - `flb_utils_read_file` and `flb_input_new` are pinned with `--function` at
    all three revisions;
  - the four libc entries are flexible;
  - the rest are in force through the `1a9b0d532` identity.

## Open decisions raised by the batch

Carried from r130 and still open:
- withdrawing `flb_lua_tomsgpack`;
- one rule for thread-local getters;
- FB-PLUGIN-CB-INIT-EXIT-CUSTODY;
- CFL-RESULT-NULLNESS-HANDOFF and the other CFL items;
- body checks for trust-only declarations.

New:

- **Matching rule for relation traits.** Should two distinct enabled impls be
  admitted as two derivations (the card's reading, as requirement 4 says), or
  refused? Refusing them would be a one-line change in `agree_signatures`, but
  it would break requirement 4.
- **`flb_input`'s `data` marker** (W47-INSTANCE-FLOW-CONTRACT-REVIEW). It could
  take the same retention vocabulary, but that would move `flb_input`'s
  callers. Four declarations and five held clauses remain.
- **Vocabulary extensions** named by the row cards (the user prefers
  extending the vocabulary to omitting contracts):
  - In-place lifecycle kinds with a member storage class: the pthread mutex,
    attribute and condattr pairs (CG25-IN-PLACE-RESIDUAL-PAIRS, R131-47).
  - A custody-only try-lock under a C04.10 amendment
    (LIBC-PTHREAD-TRYLOCK-CUSTODY, R131-47).
  - An `addrinfo` kind for `getaddrinfo` / `freeaddrinfo` (R131-48).
  - Derived-result binding in the native descriptor binding, for `fgets` and
    `readdir` (R131-48).
  - A format-literal premise excluding `%m`, for `fscanf` (R131-48).
  - Slot replacement ("consume p into slot s, releasing *s"), for
    `flb_utils_set_plugin_string_property`: 35 calls, 34 in census units
    (R131-49).
  - Member out slots for callees with several out slots, for
    `flb_utils_url_split` callers (R131-49).
  - A callback and datum kept by a child of the holder and invoked later, plus
    an out slot written only on success, for `flb_sched_timer_cb_create` and
    `flb_hs_register_endpoint` (R131-51).
  - A global that keeps a member string of a borrowed argument, for
    `flb_upstream_get_config_map` (R131-51).
- **Source observations, not validated defects:**
  - `flb_custom_new` reads an uninitialised `plugin` when
    `config->custom_plugins` is empty.
  - On failure, `flb_gzip.c:226` does not free its scratch buffer, and
    `flb_snappy.c:64` does not free its environment.

  Neither result reaches the caller.
