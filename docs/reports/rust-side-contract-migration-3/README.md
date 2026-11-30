# RUST-SIDE-CONTRACT-MIGRATION (phase 3: errno, zero-filled allocation, descriptor close)

User decision of 2026-11-30: launch phase 3 under the standing decision of
2026-11-29 ("the previous built-in contracts inside of the audit/compiler
should be retired. Or, Rust side of the contracts should be moved into e2e
test side ..."). Base `49f268f62` (main, integrate/r104), with phase 2
(`f08779787`, queued as r107) merged in as `d704050da`. Probe `dde5a26fc`,
plan and prediction `40bb58877`, semantic commits `ffb744d30` and
`e9ae9ae82`, then `ac5d5adb4` (fixture spelling) and `de95a8863` (rustfmt).

## Probe

[`scripts/probe.py`](scripts/probe.py) over the base tree, the Fluent Bit
`046accf6` checkout and phase 1's census at base ([`probe.json`](probe.json),
exit 0):

- `is_errno_location` names `__errno_location`, `__error`, `_errno` and
  `__errno`. Only `__errno_location` is in `libc-names.txt`, and libc
  declares it only for custody (`libc/errno.qv`). libc's bounds view was
  `libc/result_sets.qv` alone, and no libc module had a non-null result.
- `ZEROING_ALLOCATORS` names `calloc` (a libc name) and `rd_calloc`. Its
  body is at `lib/librdkafka-2.15.0/src/rd.h:139` (`calloc`, `rd_assert`,
  return). No module stated the fact.
- `statement_step` names `close` (a libc name, custody in `unistd.qv`). No
  module stated the fact.
- The byte writers are covered under [Byte writers](#byte-writers-reconciled-not-moved).

The census at base is phase 1's script over `49f268f62`: 1,159 hits (A 1,
B 195, C 745, D 218).

## Changes

All three items move to (i), a provider `.qv`. None is retired to the
testing-only crate.

**Generic reader.** `qcore_contract::literal_facts` (new) reads a provider's
one-fact literal-fact module of a given shape. A shape is a declaration
prefix, a fact and the one value it admits. The reader is total or refused,
like phase 2's `frame_effects`: another name, shape, clause count or value,
a callee that is no C identifier, a callee declared twice (also across the
modules bound together) or an empty module refuses, and a refused binding
admits no callee. `DeclaredCallees` holds the result. Lean
`QCore.LiteralFactBinding` proves `bind_ok`, `bind_empty`,
`another_value_refuses`, `admitted_is_declared` and the vectors.
`BINDING_VECTORS` matches Lean's `bindingVectors` line for line.

**Zero-filled allocation (rule 14e amended).**
- quirin-provider-libc's `libc/zero_filled.qv` declares `calloc`, and
  qcore-provider-librdkafka's `librdkafka/zero_filled.qv` declares
  `rd_calloc`. Each states `callee == "N"; result_zero_filled == 1;`.
- `constructed_state::zeroing_allocators()` binds both modules together
  (`include_str!`). `result_state_validates_with` takes a binding.
- `ZEROING_ALLOCATORS` is deleted.
- Unit tests:
  - `the_declared_allocators_are_the_former_table` (parity);
  - `the_zero_filled_modules_are_the_locked_ones` (both digests against the
    owning crates' `contract-inventory.lock`);
  - `a_refused_binding_validates_no_absent_state`.

**Descriptor close (rule 38c amended).**
- quirin-provider-libc's `libc/descriptor_close.qv` states
  `callee == "close"; closes_descriptor_argument == 0;`.
- `qcore_c_gateway::descriptor_closers` (new) binds it.
- `statement_step` calls `statement_step_with(..., declared())`. Its
  `callee == "close"` is now `closers.admits(callee)`.
- A refused binding reads no close. The statement is then its own lowering
  alone, as before card MK-EVENT-CELL-CROSS-FUNCTION: rule 38d's gate
  refusal on a caller's record.
- Tests: `the_declared_closer_is_the_former_name`,
  `the_descriptor_close_module_is_the_locked_one` and
  `only_a_declared_closer_closes_a_protocol_cell`. The last covers a declared
  closer, an undeclared callee, a duplicate and a wrong value.

**`__errno_location` (rule 14u amended, C09.4 and G05j amended).**
- quirin-provider-libc's new bounds module `libc/null_deref.qv` declares
  `__errno_location() -> ptr<mut, u8>` with `requires bounds_contract_v1;
  requires bounds_revision(flexible); ensures normal nonnull_result();`.
- The loader's flexible scope (`bounds_contract::flexible_scope_admits`)
  now also admits one `nonnull_result()` alone. It used to admit only a
  `result_set` with its `written_set`s.
- `providers/contracts.py sync` put the module in libc's bounds view.
  `quirin-audit pin --bounds --crate quirin-provider-libc --function
  __errno_location --pinned-at 2026-11-30T12:00:00Z` listed it in libc's
  `bounds-contracts.lock` `flexible` entries.
- So on every route that selects the null property it is in force by
  C09.4's existing standing: from the libc crate, listed, not held.
- The walker reads it through rule 14u's declared-result path.
  `is_errno_location` and its two call sites (`walk.rs`, `witness.rs`) are
  deleted.
- `contract_views` registers `__errno_location`'s `null_deref_beside`
  relation (`libc/null_deref.qv` beside `libc/errno.qv`).
  `check_null_deref_only` counts the flexible marker and `nonnull_result()`
  as pure-null clauses, so a graph-free declaration sits beside a resource
  peer that has metadata.
- The census tests count 31 functions and 33 pairs.
- Lean `QCore.FlexibleNonnullResult`:
  - `a_nonnull_result_stands_alone` and `an_admitted_scope_states_a_value`;
  - `no_declaration_reads_nothing` and
    `nonnull_needs_an_in_force_libc_declaration`;
  - `scope_vectors_hold`, tied to `FLEXIBLE_SCOPE_VECTORS`.
- Tests:
  - `a_flexible_nonnull_result_stands_alone` (`result_set_contract.rs`);
  - `qualified_formals_errno_and_generic_selections_are_read`, which reads
    `Safe` with libc's module and the proof `result:declared-result:
    __errno_location`, and not `Safe` without it.

**Narrowing, recorded.** `__error`, `_errno` and `__errno` (macOS, Windows,
newlib) are no libc name, so no provider can declare them. Their results
now read as any undeclared call's result. This is fail-closed, and no
audited unit calls them.

**Census at the tip** ([`census-diff.json`](census-diff.json)): 1,151 hits
(A 0, B 185, C 747, D 219).
- Gone: the class A hit, the two zero-filled hits, the close hit, and
  phase 2's seven reads-only hits.
- New: `contract_views`' `__errno_location` relation (D), and `"close"` in
  `literal_facts`' binding vectors (C).

## Parity (hard invariant 3)

PARITY

## Byte writers: reconciled, not moved

The seven lists ([`probe.json`](probe.json) `byte_writers`) hold 18 names,
12 of them libc names. They share only `memcpy`. Each list has its own
reading:

| consumer | names | reading |
|---|---|---|
| `callback_member_closure` `COPIERS` | memcpy, memmove, bcopy, `__builtin_memcpy`, `__builtin_memmove`, `__builtin___memcpy_chk` | copies into the destination (argument 0; `bcopy`'s is argument 1) |
| `callback_member_closure` `FILLERS` | memset, bzero, explicit_bzero, `__builtin_memset`, `__builtin___memset_chk`, `__explicit_bzero_chk` | fills with one byte value |
| `constructed_state::WHOLE_WRITERS` | the copiers and fillers above, without `__explicit_bzero_chk` | a whole-object write of the record |
| `null_deref/scope.rs` | the same fills and copies, plus `__builtin___memmove_chk`, without `bcopy` | fills or copies the object its first argument points to (`is_object_fill`) |
| `loop_owner_premises_instance` `byte_functions` | the above plus memccpy, strcpy, strncpy, read, fread, recv | writes or copies bytes through a pointer argument |
| `condvar_census`, `thread_entry_census` | memcpy | a copy at a fixed argument shape |
| `condvar_census/stop_paths` | memcpy, memmove, memset | a whole-record call in a stop path's field scan |

No two lists mean the same fact, so one `writes_bytes_argument` fact would
widen some consumers. Moving them needs one literal fact per reading, each
with its argument position: copy into argument P, fill argument P, write a
byte buffer at P. Each consumer would bind only the facts it reads. The
builtin and `_chk` forms wait for RSCM-COMPILER-BUILTINS-PROVIDER. The
follow-up is amended to say this; nothing was moved.

## Gate

GATE

## Hook points (files likely to conflict)

- `crates/qcore-c-gateway/src/legacy_descriptor_cells.rs`: `statement_step`
  becomes a wrapper of `statement_step_with` (~line 1957), and the callee test
  becomes `closers.admits(callee)`.
- `crates/qcore-c-gateway/src/constructed_state.rs`: the table becomes the
  module constants and `zeroing_allocators()` (~line 68), with the
  `result_state_validates_with` split and its tests.
- `crates/qcore-c-gateway/src/null_deref/{walk,witness,ast}.rs`: the
  `errno` branch is removed from `call_value` and the witness call.
- `crates/qcore-c-gateway/src/lib.rs`: one `pub mod descriptor_closers;`.
- `crates/qcore-contract/src/lib.rs`: one `pub mod literal_facts;`.
- `crates/qcore-contract/src/bounds_contract.rs`: the flexible-scope check
  (~line 1790) and `FlexibleScopeClause`/`flexible_scope_admits`.
- `crates/qcore-contract/src/contract_views.rs`: one `REGISTERED_RELATIONS`
  entry after `open`, and `check_null_deref_only`'s pure-null clause list.
- Tests: `compiler/tests/contract_view_census.rs`,
  `crates/qcore-contract/tests/contract_views.rs` (counts),
  `result_set_contract.rs`, `null_safety_property.rs`,
  `scripts/tests/test_contract_corpus.py`.
- Providers: libc `src/lib.rs`, both inventory locks, libc
  `bounds-contracts.lock`, `contract-load-path.json`, librdkafka
  `contracts.json`.
- Docs: rules 14e, 14u and 38c, spec C04.6.3, C04.19.4, C09.4 and the
  non-NULL list, grammar G05j. Generated: `docs/agents/gateway.md`,
  `proof/QCore.lean`.

## Follow-ups

These are in [`integration-amendments.json`](integration-amendments.json):
- retired: RSCM-ZERO-FILLED-ALLOCATION and RSCM-DESCRIPTOR-CLOSE-CLAUSE;
- amended: RSCM-REMAINING-A-AND-D (the A item is discharged, and D gains
  one relation) and RSCM-BYTE-WRITER-CLAUSE (the reconciliation).

RSCM-COMPILER-BUILTINS-PROVIDER is untouched: it still waits for the user's
choice of owner.
