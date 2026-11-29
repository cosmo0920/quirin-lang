# RUST-SIDE-CONTRACT-MIGRATION (phase 1: census and first batch)

User decision of 2026-11-29: "we must migrate Rust side only contracts or
mechanism to contracts side if possible." Base `1c948fa14` (integrate/r96).
Probe `166a1344e`, prediction `2cf8c5d9c`, semantic commit `dedab0f43`.

## Census

[`scripts/census.py`](scripts/census.py) scans every string literal in
`crates/*/src/**/*.rs`, outside comments and `#[cfg(test)]` items, whose text
is a C symbol: a function some provider `.qv` declares, a name in
quirin-provider-libc's `libc-names.txt`, or a compiler builtin (`__builtin_*`,
`__atomic_*`, `__sync_*`, `__c11_atomic_*`). Hand-written rules classify each
hit; a hit no rule matches fails the script, so the census is total over the
scan. [`census.json`](census.json) is the base census, with every row and
each group's names, files and missing piece. The SHA-256 of its 987 inputs
(every scanned `.rs`, every provider `.qv`, `libc-names.txt`) is in
[`census.inputs.sha256`](census.inputs.sha256), and the digest of that listing
is in `census.json` (`6fc94c5b…`).

The scan has a bound: it finds a fact only where Rust spells a C name as a
whole string literal. A name built by `format!`, matched by prefix, or absent
from the universe (`__assert_rtn`, `longjmp`, `__error`) is not counted; the
groups below name them where a counted row sits beside them.

| class | base hits | tip hits | meaning |
|---|---:|---:|---|
| A-migrated | 6 | 0 | moved by this card |
| A | 1 | 1 | expressible now, not moved |
| B | 195 | 195 | needs vocabulary or loader support |
| C | 745 | 745 | not a contract |
| D | 214 | 214 | mechanism that could become data |
| total | 1,161 | 1,155 | |

By crate (base): qcore-c-gateway A 1, A-migrated 6, B 194, C 141, D 37;
qcore-contract C 32, D 137; qcore-verification C 202, D 5;
quirin-source-analysis B 1, C 88, D 1; quirin-audit-plugin-libcurl D 34;
qcore-audit C 88; qcore-frontend C 127; qcore-core C 40; plugin-measure C 20;
plugin-openssl C 3; plugin-libevent C 2; qcore-schemas C 1; qcorec C 1.

**Class A, not moved: `__errno_location` (1 hit, `null_deref/ast.rs`).**
`nonnull_result()` (G05e) states it, and the null pass already reads declared
non-null results. Moving it needs a libc null-property module (there is
none), every route selection that runs the null pass to load it, and it
changes the proof label (`c11-7.5p2-errno:` becomes `declared-result:`) and
the consulted set. The spellings `__error`, `_errno` and `__errno` have no
provider.

**Class B groups** (each needs what is named; none can move yet):

| group | hits | where | what is missing |
|---|---:|---|---|
| nonzero-argument premise | 6 | `bit_count_builtins` | a site premise "argument P is proved nonzero on the call's path" (`resource_literal_argument` states equality to a literal only) bound to rule 94's guard reader; a provider for compiler builtins; an LLP64-stable operand type for the `l` widths |
| value-identity builtins | 18 | 11 gateway modules | a clause "the result is the value of argument P", read by the condition readers (`__builtin_expect`, `__builtin_expect_with_probability`) |
| byte writer | 56 | 7 modules | a clause "the call writes the bytes argument P points to" (`resource_borrowed` is custody only; `written_set` is an integer slot set); the `__builtin_*`/`_chk` forms need a builtins provider |
| reads only | 7 | `list_length_bound` | a clause "reads only its arguments, writes no object" |
| zero-filled allocation | 2 | `constructed_state` | a result mode "a fresh, zero-filled object" |
| no-return outside custody | 14 | `null_deref/ast`, `condvar_census` | the null pass and the census reading `resource_no_return()` (`abort`, `exit`, `__assert_fail` are declared); `_exit`, `_Exit`, `quick_exit` are undeclared, and declaring them would widen the custody route; non-local exits are `UNDECLARABLE_C_NAMES`; builtins need a provider |
| mutex and thread identity | 12 | `condvar_census`, `stop_paths` | `resource_thread_sync` operations for lock, unlock, mutex destroy and broadcast, and thread-identity facts (`pthread_self`, `pthread_equal`, `pthread_kill`, detach) |
| thread spawn | 6 | 4 modules | `pthread_create`'s entry and argument: rule 10j's libc callback declarations (queued r97 LIBC-CALLBACK-DECLARATIONS) |
| compiler builtins | 73 | atomics, va_list, null walk | a builtins provider and vocabulary for atomic forms, the `va_list` protocol, `alloca`, `object_size`, `constant_p` |
| descriptor close | 1 | `legacy_descriptor_cells` | a clause "the callee closes the descriptor cell its argument names" |

**r90's `bit_count_builtins::BUILTINS` is class B.** No clause can state
"custody-neutral only under the guard premise": a declaration's premise
narrows the call sites it applies to only by a literal argument (C04.5), and
nothing binds a premise to rule 94's path reading. A declaration also needs a
signature, which a builtin does not have, and `unsigned long` is 32 bits on
LLP64.

**Class D** (could become data): Fluent Bit census bindings (38 hits:
`condvar_census`, `thread_entry_census`, `loop_owner_*`, `lifecycle_census`;
quirin-provider-fluent-bit could own a data file); chunkio's `LIFECYCLE_API`
(5; qcore-provider-chunkio); `contract_views::REGISTERED_RELATIONS` (27; a
provider-side relation manifest); `caller_frame::FRAMES` (2;
qcore-provider-librdkafka); `descriptor_observation`'s interposed-call kinds
(108; beside `library/descriptor_native_observation.qv`); the libcurl
checker's binding table (34; generated from quirin-provider-libcurl's
declarations).

**Class C** (745): words that collide with libc names (`read`, `write`,
`open`, `access`, `link`, `exit`), JSON keys, census and evidence identities
(Cycle 18 fixtures, chunkio teardown sources, Monkey bindings), Clang syntax
nodes and source-location builtins, the loader's `UNDECLARABLE_C_NAMES`,
constraint 27's refusal list, the C the Quirin compiler emits, and Quirin's own
standard library names. Leave them.

## The first batch: the condvar census's six thread-sync roles

**Before.** `condvar_census::FLUENT_BIT_SYNC` named `pthread_join`,
`pthread_cond_wait`, `pthread_cond_timedwait`, `pthread_cond_signal`,
`pthread_cond_init` and `pthread_cond_destroy` as the census's join, wait,
timed wait, signal and condvar init and destroy. quirin-provider-libc's
`libc/pthread_sync.qv` already declares each one with `requires
resource_thread_sync(OBJECT[, MUTEX], OPERATION);` (card
W47-CONDVAR-JOIN-PUBLICATION), reviewed and pinned.

**Probe** (`166a1344e`, [`scripts/probe_sync_roles.py`](scripts/probe_sync_roles.py),
[`probe-sync-roles.json`](probe-sync-roles.json)): each role is declared by
exactly one function, the same name the Rust table held, with the condvar or
thread first and a wait's mutex second, which are the positions the census reads. Exit 0.

**After** (`dedab0f43`). `condvar_census::declared_roles` (new module)
binds the roles from the declarations (`ThreadSyncRoles::from_declared`, over
`contract_loader::thread_sync_obligations`). The binding is total or refused.
A role no declaration names, one two functions declare, or one whose clause
binds other positions refuses it, and the census then gets no tables.
`SyncTables` is now the declared roles plus the program table
(`ProgramSyncTables`, `FLUENT_BIT_PROGRAM_SYNC`), which no longer names the
six callees. Lock, unlock, broadcast, mutex destroy, spawn wrappers,
allocators, releases, exits and refusals stay there, because no
`resource_thread_sync` operation states them.
`quirin_source_analysis::condvar_join_census::fluent_bit_sync(path, module)`
builds the tables. The census example now requires `--thread-sync-module`
(exit 2 without it or on a refused binding). No provider contract, lock,
profile or route changed, so `providers/contracts.py sync` and `quirin-audit
pin` have nothing to do and QL010 is untouched.

**Rule** 10q amended in place (no new id; 110 unused). **Lean**
`QCore.ThreadSyncRoleBinding` with `AuditThreadSyncRoleBinding.lean`:
`bindOne_ok` (a bound role has exactly one declaration at the read
positions), `bindOne_undeclared`/`_ambiguous`/`_positions`, `bindAll_ok`,
`bindAll_refuses`, `bound_roles_are_declared`, `an_undeclared_role_refuses`,
and `binding_vectors_hold`. `BINDING_VECTORS` is Lean's `bindingVectors` line
for line (`binding_vectors_are_lean_s`), and so is the role order (`roleOps`).
The six names had no Lean model before. `QCore.CondvarJoin` decides sites
and never named a callee, so no existing theorem's binding moved.

**Tests.** The gateway unit tests (`tests/unit/condvar_declared_roles.rs`)
cover the vectors, the Lean tie, the provider module binding exactly the
table's six names (parity), and the empty environment refusing.
quirin-source-analysis's three census suites read the provider module, plus
`a_module_without_every_role_gives_no_tables`.

## Parity (hard invariant 3)

Base `1c948fa14` against tip `dedab0f43`, each built in release mode from
its own `git archive` tree ([`scripts/run.sh`](scripts/run.sh); binary
digests in [`binaries.sha256`](binaries.sha256)), over the prepared Fluent
Bit `046accf6` inputs. The summary is [`parity.json`](parity.json), written
by [`scripts/parity.py`](scripts/parity.py).

| route | base | tip | moved rows |
|---|---|---|---:|
| condvar census, plain ([`scripts/condvar.sh`](scripts/condvar.sh)) | 1,370,334 B, `710be040…` | identical | n/a |
| condvar census, with `lib_engine_thread.qv` | 2,492,540 B, `35c15d27…` | identical (after replacing each side tree's path, which the output records as `module`) | n/a |
| opt-in `current --monkey-linked` | 4,740 rows: Safe 1,205, Unknown 3,526, Pending 2, Unsafe 7 | the same | 0 |
| fluent-bit-system | 234 rows: Safe 65, Unknown 167, Unsafe 2 | the same | 0 |

This matches the prediction: no route row moves and no Unknown→Safe. The
base's first opt-in attempt (`run-base/opt-in`) is kept but not used as
evidence. It named the pre-archive path of `opt_in_providers.py`, selected
no provider, and the audit refused it (exit 1). The evidence is
[`scripts/rerun-opt-in.sh`](scripts/rerun-opt-in.sh)'s rerun from the same
side tree and binary (`opt-in-2`, exit 0). The tip's run took the corrected
path the first time. Tip `e5b3051bd` adds only a type alias
(`clippy::type_complexity`) on top of the measured tip. The pinned
`quirin-audit measure --declared` routes cannot run on this host, so none
was attempted and nothing is recorded for them.

## Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 1c948fa14
--out private/gate` (full mode, because the diff reaches qcore-c-gateway)
exited 1 (`private/gate/gate.json`):

- submodules, fmt: 0.
- rust suite: 0. 728 units, 10,531 passed, 0 failed, 24 ignored.
- both reevaluation probes: 0.
- Lean: 0, 548 audits.
- clippy: 101. The run started before `e5b3051bd` and flagged
  `type_complexity` in `declared_roles.rs`. Rerun on the committed tip
  (`private/clippy2.log`), `cargo clippy --all-targets -- -D warnings`
  exits 0.
- Python suite: 1, with 834 tests and 2 failures:
  - `test_report_hygiene` failed because `docs/reports/INDEX.md` was stale
    after this card's new report directory. I regenerated it with
    `build_docs_index.py`, and `check_report_hygiene.py` now passes.
  - `test_build_matrix_sections` reports
    `dimensions.named_followups 1155 != 1154`. This is a **base failure**:
    the matrix is unchanged since `1c948fa14`, which already has it. I
    did not fix it.

The provider gate did not run (no `providers/` change). The LLP64 fixture
scan over the changed test files exits 0.

## Hook points (files likely to conflict)

- `crates/qcore-c-gateway/src/condvar_census.rs`: `mod declared_roles` and
  its re-export, the `SyncTables`/`ProgramSyncTables` split, the constant's
  rename, and `tables.roles.*` at the role reads (lines ~1245-1290,
  1495, 1712, 2179, 2214, 2442, 2523-2528, 2703-2755, 2929).
- `crates/qcore-c-gateway/src/condvar_census/stop_paths.rs:960` (one read).
- `crates/quirin-source-analysis/src/condvar_join_census.rs` (the re-export
  and `fluent_bit_sync`), its example, and its three census test files.
- Generated: `docs/agents/gateway.md`, `proof/QCore.lean`.

## Follow-ups

One per class B group and one for the remaining A and D items, in
[`integration-amendments.json`](integration-amendments.json). None duplicates
a matrix entry. Related entries stay as they are: K2-BUILTIN-BIT-COUNTS,
BUILTIN-EXPECT-*, BUILTIN-FRAME-STORAGE, CG26-VA-PROTOCOL-PRECISION,
CG28-LEGACY-SYNC-BUILTINS, CALLEE-EFFECT-RESOURCE-VOCABULARY,
W47-CONDVAR-JOIN-AUDIT-ROUTE.

Staleness found: K2-BUILTIN-BIT-COUNTS's title still says the calls "stay
refused; needs a user decision". Its body records the decision and rule 94's
partial discharge.
