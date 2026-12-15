# FQ-49: FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT

Card FQ-49, base `24d4db098`, branch `card/fq-49-fb-thread-pool-flush-signature-drift`.
Follow-up `FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT` (triaged by FT-4, effort S,
area providers/contracts).

## Increment paragraph

**FQ-49 FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT** (2026-12-15; base `24d4db098`).
`task_users.qv` declared `flb_output_thread_pool_flush(task, out_ins, config)`
(borrowed x3, user-neutral). Fluent Bit 20116090a changed the function to take
one `struct flb_output_dispatch *`, and that is its form at 1a9b0d532 and at
the live lock revision 26af7778. The provider lock still paired the
three-formal contract text with a 26af7778 identity that hashes the
one-formal source. The card measured the declared-ABI check on the
preprocessed 1a9b0d532 units `src/flb_output.c` and `src/flb_output_thread.c`
with the production decision (`declared_abi_census`). It withdraws the old
declaration in both units (`abi-arity-disagreement`), so the stale text was
never applied there. The card removes that declaration. In its place,
`flb_output_thread.qv` declares the current form as a C04.13 return-code
disposition: on `-1` the caller keeps the dispatch (`resource_owned`), and
on any other value the worker's queue takes it (`resource_consumed`). That
is how the body behaves: both `-1` exits come before `mk_list_add`. The
census now reports the declaration as `agreed` in both 1a9b0d532 units, and
as withdrawn in both 046accf6 units, where the three-formal prototype
remains. `quirin-audit pin` re-pinned the entry at 26af7778, voiding the old
identity, and the source digests are unchanged. Three executed Clang
controls load the production module: a caller that tests against `-1` is
`Safe`; destroying on the success edge or leaking on `-1` is `Unsafe`; a
discarded result is refused as `relational-untested`; and under the
three-formal prototype the declaration is withdrawn
(`abi-arity-disagreement`). No in-tree verdict lock or pinned expectation
moves. The follow-up is retired, and `PIN-RECORDS-ABI-DISAGREEING-DECLARATION`
is registered for the pin tool's gap that let the drift land.
([report](../../reports/fq-49-fb-thread-pool-flush-signature-drift/README.md))

## Check before building

- `git log --oneline 24d4db098 --grep FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT`
  finds nothing: the follow-up was still open.
- The follow-up text is partly stale. The lock identity is reviewed at
  **26af7778** (the live lock set's tie), not 1a9b0d532. Both revisions have
  the one-formal prototype (`include/fluent-bit/flb_output_thread.h:109`) and
  an identical body (`src/flb_output_thread.c:669-703`). 1a9b0d532 is an
  ancestor of 26af7778.
- The signature changed in Fluent Bit `20116090a` ("output_thread: recover
  deferred dispatch results safely"). Its parent, 046accf6, 66910c10 and
  90978ac6 keep the three formals.

## Measurement: the declared-ABI check at 1a9b0d532

The units were preprocessed from the real git checkout
`private/fb-1a9b0d532/fluent-bit-clang-source` (HEAD `1a9b0d532ff3`, clean),
using its own compile database, with
[preprocess_units.py](evidence/preprocess_units.py). The 046accf6 units came
from `private/fb-046accf6` in the same way. The tool was the production
decision `cargo run -p qcore-c-gateway --example declared_abi_census`, run
with each side's two modules (`task_users.qv`, `flb_output_thread.qv`).

| Units | Base modules | Card modules |
|---|---|---|
| 1a9b0d532 `flb_output.c`, `flb_output_thread.c` | `withdrawn:abi-arity-disagreement` x2 | `agreed` x2 |
| 046accf6 `flb_output.c`, `flb_output_thread.c` | `agreed` x2 | `withdrawn:abi-arity-disagreement` x2 |

Every other contracted name in these units has the same outcome on both
sides. Raw rows: [before-1a9b](evidence/abi-census-before-1a9b.tsv),
[after-1a9b](evidence/abi-census-after-1a9b.tsv),
[before-046a](evidence/abi-census-before-046a.tsv),
[after-046a](evidence/abi-census-after-046a.tsv). SHA-256 of the preprocessed units (kept in `private/`, not committed):

| Unit | SHA-256 |
|---|---|
| 1a9b0d532 `flb_output.c.i` | `45eab8ed6e6771e0dd484bc304c355b27df7166e4ecb4be01f4793a40dc6ad2b` |
| 1a9b0d532 `flb_output_thread.c.i` | `d047ead3494ee7c97ebdb3f6d03981488095a2584ac165bf33ec9d6a36dddcaa` |
| 046accf6 `flb_output.c.i` | `f124cae09e3640675b492a6a14f4c52c68f5430d9d358eebe6b8097a803892fc` |
| 046accf6 `flb_output_thread.c.i` | `183f0ed62fca5a571e510b027924a24360e5f5782d3f4194ca4329fcbdb885ce` |

The module header's claim holds: the mismatched declaration was withdrawn
(`Unknown`) and never applied at 1a9b0d532/26af7778. It was not a
soundness defect. It was an identity naming a signature the source no
longer has, and a declaration that served no current revision.

**At the older revisions.** The old declaration agreed at 046accf6. It was
not in force there on a pinned route, though, because its only identity was
at 26af7778, whose header digest differs from 046accf6's; the pinned routes
hold such a call as `contract-pin-mismatch`. After the card the new
declaration is ABI-withdrawn there. Both readings are non-Safe.

## What changed, file by file

- `providers/quirin-provider-fluent-bit/contracts/fluent_bit/task_users.qv`:
  the three-formal declaration is removed. Its section now says where the
  current form is declared and why.
- `providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_output_thread.qv`:
  the new declaration is added, with its audited reading of the body at
  26af7778 (the same at 1a9b0d532):

  ```qv
  extern fn flb_output_thread_pool_flush(dispatch: ptr<mut, u8>) -> i32
  contract {
      requires resource_contract_v1;
      ensures normal resource_on_return(eq, -1, resource_owned(dispatch, nonnull));
      ensures normal resource_on_return(ne, -1, resource_consumed(dispatch, nonnull));
      ensures normal resource_return_none();
  };
  ```

  `dispatch` is non-null because the body reads `dispatch->out->tp` before
  any test. The two `-1` exits (no worker; worker shutting down) come before
  `mk_list_add(&dispatch->_head, &th_ins->dispatch_queue)`. The only other
  exit returns `0` after the link, even when the wake-up write fails. Classes
  `eq -1` / `ne -1` were chosen over `eq 0` / `ne 0` because the caller
  (`flb_output_task_flush`, `src/flb_output.c:873-874`) tests `ret == -1`.
  With `eq 0` / `ne 0`, its false edge would reach two disagreeing classes
  and refuse. The old `resource_user_neutral()` clause cannot sit beside a
  C04.13 disposition (sibling restriction 7). The disposition is withheld
  from the function map, so counted-user consumers see an uncontracted
  callee here, as they did while the old declaration was ABI-withdrawn.
- `providers/quirin-provider-fluent-bit/contracts.lock`: re-pinned by
  `quirin-audit pin --source-root <26af7778 clone> --crate
  quirin-provider-fluent-bit --function flb_output_thread_pool_flush`. The
  module moves, the contract digest changes to `53636609…`, and the stamp is
  now `2026-12-15T04:53:04Z`. The tool reported "contract text changed; 1
  earlier identity voided" and a new 26af7778 identity. The site digests
  (`7101615b…`, body `3e34bc06…`) are unchanged, because they always hashed
  the one-formal source. `pin --check` against the 1a9b0d532 checkout gives
  "in force through the identity reviewed at git 26af7778".
- `providers/quirin-provider-fluent-bit/contract-inventory.lock`: regenerated
  by `providers/contracts.py sync`. `flb_output_thread.qv` goes from 1 to 2
  declarations and from 3 to 7 clauses, and the new entry is in the
  `relational` table. `task_users.qv` goes from 9 to 8 declarations and from
  50 to 44 clauses. The function-map total drops by one and the relational
  total rises by one. No other lock, view or manifest changes.
- `crates/qcore-c-gateway/tests/relational_postconditions.rs`: adds three
  tests that load the production `flb_output_thread.qv` through
  `include_str!`, beside the `q_*` fixtures:
  - `the_pool_flush_disposition_keeps_the_dispatch_only_on_minus_one`
    (positive): the stored-result `ret == -1` shape of
    `flb_output_task_flush` and an inline `!= -1` test are both `Safe`, with
    the certificate rechecked.
  - `the_pool_flush_disposition_refuses_every_violating_or_untested_caller`
    (negative): destroying on the success edge is `Unsafe`; keeping the
    dispatch on `-1` without destroying it is `Unsafe` (Leak); a discarded
    result is refused as `relational-untested`; and an `== 0` test does not
    separate the classes, so it is not Safe.
  - `the_pool_flush_declaration_is_withdrawn_under_the_three_formal_prototype`
    (ABI control): with the 046accf6 prototype in the unit, the tested caller
    is not Safe, refused as `abi-arity-disagreement`.

No file under `crates/*/src` or `compiler/src` changes. No gateway rule
changes, so there is no Lean change: the disposition uses the existing
C04.13 vocabulary, whose consumer is rule 11r (`QCore.RelationalPost`).
Theorems added: none.

## Verdict movement

- No in-tree verdict lock, fixture or pinned expectation reaches
  `src/flb_output.c` or `src/flb_output_thread.c`. A `git grep` for the unit
  names and for `flb_output_task_flush` under the test fixtures finds
  nothing.
- `compiler/tests/contract_loader.rs` keeps the three-formal entry in its
  frozen base-25508ccaf `old` table. The comparison skips a relational
  declaration (`relational_contract(&name).is_some()`), so the entry is no
  longer consulted. The test passes unchanged.
- **Not measured:** the live-route verdict of `flb_output_task_flush` at
  26af7778. The `core-throttle` and `system` selections include
  `src/flb_output.c`, and there the call is now contracted where it used to
  be ABI-withdrawn. Any movement on that row is precision through the
  existing rule 11r over a declaration that agrees with the source and
  matches its body by reading. The supervisor's next live measurement will
  show it.
- The W45 slice at 046accf6 (`W45-FB-CROSS-UNIT-USER-PREMISES`, OR-7) used
  the three-formal `resource_user_neutral` premise. That declaration no
  longer exists, so a fresh run of that slice at 046accf6 sees the call
  uncontracted. The movement can only be towards Unknown. The follow-up is
  amended to say so.

## Findings

1. **The pin tool records an identity for a declaration the declared-ABI
   check withdraws at that revision.** `quirin-audit pin` hashes the source
   sites and the contract text independently. It never compares the
   declared arity or types with the prototype it hashes. That is how a
   three-formal contract got a 26af7778 identity over a one-formal
   prototype. This is fail-closed at audit time, because the ABI check
   withdraws it, but the lock then claims a review that could not have
   passed. Registered as `PIN-RECORDS-ABI-DISAGREEING-DECLARATION`. Whether
   other lock entries drift the same way was not measured here.

## Open

Nothing remains of the follow-up. Registered:
`PIN-RECORDS-ABI-DISAGREEING-DECLARATION`. Amended:
`W45-FB-CROSS-UNIT-USER-PREMISES`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/contracts.lock` and
`contract-inventory.lock` (regenerate with `quirin-audit pin` and
`providers/contracts.py sync` on a conflict);
`crates/qcore-c-gateway/tests/relational_postconditions.rs` (appended
section); `docs/reports/INDEX.md` (generated).

## Gate

Measured on card commit `65cf24546` (base `24d4db098`). Logs are under the
worktree's `private/gate/` and `private/fq49/`.

| Command | Exit | Counts |
|---|---:|---|
| `env.sh python3 scripts/gate_scope.py --base 24d4db098 --out private/gate` (scoped; 17 steps) | 0 | all 17 steps passed |
| ... fmt, clippy (root plus 4 scoped), provider fmt and clippy | 0 | |
| ... python suite | 0 | 933 tests |
| ... provider package build, verify-all, verify libevent | 0 | 5 packages verified |
| ... rust-suite (7 packages plus 44 targets) | 0 | 3,673 passed, 0 failed, 10 ignored |
| ... provider-test (`cargo test` on providers) | 0 | 224 passed, 0 failed, 1 ignored |
| ... reevaluation_probe, reevaluation_followup | 0, 0 | |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 668 Lean audits |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --test relational_postconditions -- -D warnings` | 0 | |
| `providers/contracts.py sync` / `check` | 0 / 0 | |
| `cargo test -p qcore-c-gateway --test relational_postconditions` (targeted) | 0 | 22 passed (3 new) |
| `cargo test -p qcore-compiler --test contract_loader --test qcore_contract_corpus` (targeted) | 0 | 11 + 6 passed |
| LLP64 fixture scan over the changed tests | 0 | 0 counted |
| `scripts/apply_amendments.py ... --check`; `check_report_hygiene.py` | 0; 0 | |
