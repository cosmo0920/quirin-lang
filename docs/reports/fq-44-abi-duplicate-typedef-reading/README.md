# FQ-44: a typedef name recorded twice composes to one exact reading

Card FQ-44 (Batch J of the follow-up queue; triaged by
[FT-3](../ft-3-followup-triage/README.md)), discharging
`ABI-DUPLICATE-TYPEDEF-READING`. Base `24d4db098`; branch
`card/fq-44-abi-duplicate-typedef-reading`; implementation commit `955ea122f`.

**Increment paragraph.** **FQ-44** (base `24d4db098`, discharges
`ABI-DUPLICATE-TYPEDEF-READING`; gateway rule 12u amended, contract
specification C04.1 item 3; Lean `QCore.DuplicateTypedefReading`). The
declared-ABI reader (`legacy_declared_abi.rs`, `read_typedefs`) recorded a
name typedef'd twice to different target words as unresolved, so glibc's
`typedef __gnuc_va_list va_list;` beside Clang's
`typedef __builtin_va_list va_list;` withdrew `rd_kafka_error_new_v(…, va_list
ap)` with `abi-unreadable-declaration` in every librdkafka unit. The reader
now keeps every distinct recording of a name. A name with more than one is
read only when every recording, resolved through links that are pure renames
(exactly one typedef name, no qualifier), reaches one exact specifier spelling
and pointer depth. That spelling reinterprets no word, so it is the same type
on LP64 and LLP64. Disagreeing recordings (a block-scope typedef shadowing the
name with another type included), an unread, qualified or over-deep link, and
recordings that resolve only to a shape without type identity still refuse.
Declared-ABI census over the 1,036 preprocessed Fluent Bit `046accf6` units
that typedef a name twice (466,464 rows, resource view
`cycle19-resource-contracts.json`): exactly 58 rows move, all
`rd_kafka_error_new_v` from `withdrawn:abi-unreadable-declaration` to `agreed`,
one per librdkafka unit; no other row moves. Verdicts were not re-measured on
a route (`ABI-DUPLICATE-TYPEDEF-CALLER-VERDICTS`).

## 1. Check before building

`git log --oneline 24d4db098 --grep ABI-DUPLICATE-TYPEDEF-READING` is empty.
At the base `read_typedefs` still inserted `TypedefTarget::Unresolved` for any
second reading unequal to the first, and the loader-ABI table pinned that with
the row "a typedef declared twice to different targets is not resolved"
(`unsigned long` vs `int`), which still holds. Contract specification C04.1
item 3 and rule 12u recorded the duplicate-typedef `va_list` refusal as tracked
by this follow-up, not as a decision to keep it. The follow-up text matches the
code.

The measured cause was confirmed on the real unit. `rdkafka_error.c`,
preprocessed from its `046accf6` compile command, carries
`typedef __builtin_va_list __gnuc_va_list;` (line 749),
`typedef __gnuc_va_list va_list;` (930) and
`typedef __builtin_va_list va_list;` (13,529).

## 2. What changed

- `crates/qcore-c-gateway/src/legacy_declared_abi.rs`: `read_typedefs` gathers
  every distinct recording per name. One recording keeps its reading as
  before. Two or more go through the new `compose_duplicate_readings`, which
  resolves each recording with the new `exact_reading` and answers only when
  all of them reach one `TypedefTarget::Declarator`.
  - `exact_reading` follows a link only when its specifier list is exactly one
    word that the unit typedefs. A link named more than once composes
    recursively.
  - It folds pointer depth onto a `Declarator` or untagged `Aggregate` only.
  - A word the unit does not typedef (`__builtin_va_list`) is the type.
  - Unread recordings and the `TYPEDEF_DEPTH_LIMIT` are `None`.
  - Every other case keeps `Unresolved`, exactly as before.
  - Because it is shared, `declared_type_id` (rule 11y's identity) reads such a
    name too; the census shows it moves nothing else.
- `crates/qcore-c-gateway/tests/loader_abi.rs`: eight control rows in the
  admission table and two tests (§4).
- `crates/qcore-c-gateway/tests/vectors/duplicate_typedef_reading.vectors.json`:
  16 rows; generated `proof/QCore/Vectors/DuplicateTypedefReadingVectors.lean`.
- `proof/QCore/DuplicateTypedefReading.lean` and
  `proof/AuditDuplicateTypedefReading.lean`, both new.
  `proof/QCore.lean` was regenerated.
- `docs/agents/rules/12u.md` (amended; `va_list` paragraph and a new FQ-44
  paragraph), regenerated `docs/agents/gateway.md` and `docs/agents/README.md`.
- `docs/QCORE_CONTRACT_SPEC_r0_3.md` C04.1 item 3: the duplicate-typedef clause
  moves out of the `va_list` refusal list into its own bullet.

No change under `compiler/src`. The one change under `crates/*/src` is the
reader widening above, which is semantic rather than an extraction.

## 3. Theorems (`QCore.DuplicateTypedefReading`, 12, audited)

The model has three parts. `Exact` is a resolved recording: `spelled` (a
`Declarator`), `aggregate`, `otherShape` or `unread`. `fold` adds pointer
depth. `compose` is `compose_duplicate_readings`.

- `a_composed_reading_is_every_recordings_reading`: when `compose` answers,
  every recording resolved to exactly that spelling. This is the soundness
  statement.
- `no_recording_refuses`, `an_unread_recording_refuses`,
  `a_shape_recording_refuses`, `disagreeing_recordings_refuse`: the four
  refusals. The last one is how block-scope shadowing with another type is
  read.
- `agreeing_recordings_compose` and `the_va_list_pair_composes`: the admission
  is not vacuous.
- `a_folded_reading_is_spelled_only_from_a_spelling` and
  `a_pointer_to_a_shape_never_composes`: a pointer fold never manufactures a
  spelling.
- `the_widening_only_adds`: the base composed no pair of distinct recordings,
  so every answer now given was a refusal before.
- `compose_two_composes_only_agreement` and `compose_two_refuses_every_shape`:
  the decision table the binding replays.

Vectors: `compose_two_vectors_hold` and `compose_two_vectors_count` (16).
There are no project axioms; the module uses only `propext` and `Quot.sound`.

## 4. Rust binding and controls

`duplicate_typedef_reading_decision_vectors_hold` (`loader_abi.rs`) writes
each row as two distinct recordings of `k_t`. The first goes through a renamed
link (`k_va`, `k_uint`, `k_agg`, or an unread `int * const *`). The second is
written directly. The test runs `declared_abi_census` against a `va_list`
contract and a `u32` contract. Agreement with either contract is the composed
reading. A refusal must be `abi-unreadable-declaration` under both contracts;
any other outcome panics.

`the_glibc_and_clang_va_list_recordings_compose` replays the real header
triple. `k_error_new_v(int, const char *, va_list)` agrees, and
`va_list *` stays unread.

Admission-table rows, two positive and six negative:
- Positive: a renamed `unsigned int` pair agrees with `u32` and still
  disagrees with `i32`, and a pointer level folds through the renamed link.
- A block-scope typedef of the same exact type composes.
- A block-scope `typedef int` shadowing `unsigned int` refuses.
- A `const`-qualified link refuses (it is not followed).
- Two untagged aggregates refuse (no type identity).
- An unread link poisons the pair.

The existing duplicate row (`unsigned long` vs `int`) is unchanged.

## 5. Measurement

The census used preprocessed units, not a route run, as the brief prefers.
All 1,393 C units of `private/fb-046accf6/fluent-bit-clang-production/compile_commands.json`
were preprocessed with their own commands. A lexical sweep kept the 1,036 that
typedef some name twice with different text: `va_list` in all 1,036, and
`rd_kafka_Uuid_t`, `rd_kafka_metadata_internal_t` and `rd_kafka_cgrp_t` in 58.
The latter are tagged-definition pairs that the reader already composed.
The `declared_abi_census` example ran over those units with
`cycle19-resource-contracts.json`, built once from the base source and once
from the card's source. Movement is in
[evidence/census-moves.json](evidence/census-moves.json).

| outcome | base | tip |
| --- | ---: | ---: |
| agreed | 448,237 | 448,295 |
| withdrawn: abi-unreadable-declaration | 7,179 | 7,121 |
| withdrawn: arity / parameter / return / ambiguous | 1,477 / 881 / 703 / 3 | unchanged |
| undeclared | 7,984 | 7,984 |

The 58 moved rows are all `rd_kafka_error_new_v`, one per librdkafka unit. On
`rdkafka_error.c` alone, base agreed 71 and withdrew 1 (`rd_kafka_error_new_v`);
the tip agrees 72.

The four callers the follow-up names (`rd_kafka_error_new`, `_fatal`,
`_retriable`, `_txn_requires_abort`) now see the contract in force, which
declares a nullable owned result. Their verdicts were not re-measured: no
route was run, because the shared audit queue is busy. The move is in the
direction the declared contract governs. A caller that drops or leaks the
result is now read against the contract rather than refused. A route run on
the merged tip decides each verdict. `rd_kafka_error_new_v`'s own body keeps
its inner-block `va_list ap2` refusal (`CG26-VARIADICS` follow-up), which is
unrelated.

## 6. What stays open

- `ABI-DUPLICATE-TYPEDEF-CALLER-VERDICTS` (registered): the route-level
  verdict movement of the 58 units' callers of `rd_kafka_error_new_v`.
- `ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING` (registered): a typedef shape that
  `read_typedef_declarator` does not recognise at all (`None`, for example an
  array typedef `typedef int k_t[4];`) is skipped rather than recorded, so it
  never poisons another recording of the same name. At file scope C forbids
  the conflicting redefinition. A block-scope one changes only declarations
  inside that block, which this reader does not separate. This is
  pre-existing, not introduced here; no corpus instance was measured.

## 7. Findings

- The LLP64 fixture scan counts one hazard in `loader_abi.rs`: `unsigned long`
  in `the_production_entry_point_and_the_certificate_agree_with_the_census`
  (line 1444 at the base). It predates the card. The card's rows add none.
- The `declared_abi_census` example rejects the schema-1 load-path and
  schema-2 corpus manifests. It accepts `cycle19-resource-contracts.json`,
  which is what the measurement used.

## 8. Files likely to conflict

`crates/qcore-c-gateway/tests/loader_abi.rs` (the ROWS table and the file
tail), `docs/agents/rules/12u.md`, `docs/QCORE_CONTRACT_SPEC_r0_3.md`
(C04.1 item 3), and the generated `proof/QCore.lean`,
`docs/agents/gateway.md`, `docs/agents/README.md` and `docs/reports/INDEX.md`.

## 9. Gates

See the table below; logs are under the worktree's `private/`.

| command | exit | counts / log |
| --- | ---: | --- |
| `gate_slot.py lean -- gate_lean.py --module QCore.DuplicateTypedefReading --module …Vectors --audit AuditDuplicateTypedefReading.lean` | 0 | 2 targets, 1 audit, 14 `#print axioms`; `private/lean-module.log` |
| `cargo test -p qcore-c-gateway --test loader_abi` | 0 | 19 passed; `private/loader_abi.log` |
| targeted suites (`cg26_variadics`, `abi_enum_const_pp`, `libc_gap_declarations`, `clang_gap_phase4`, `va_loop_pointer_arg`, `loader_abi`) | 0 | 22 / 12 / 16 / 36 / 10 / 19 passed; `private/targeted.log` |
| `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | `private/win-clippy.log` |
| `cargo fmt --all -- --check` | 0 | |
| `gateway_verdicts.py check --base 24d4db098` | 0 | 25 locks, 322 suites |
| `gen_decision_vectors.py --check`, `gen_rule_docs.py --check`, `gen_lean_roots.py --check` | 0 | 32 vector files; 314 rule files; 757 modules |
| LLP64 fixture scan over changed tests | 1 | 1 counted, pre-existing (§7) |
| `check_lean_audits.py` (gate lean step) | 0 | 669 audits |
| `gate_scope.py --base 24d4db098` (scoped, at `3acddf095`) | 0 | 8 steps: fmt, clippy, lean 669 audits, python 933 tests, rust suite 777 units / 11,256 passed / 0 failed / 25 ignored, both reevaluation probes; `private/gate/gate.json` |
