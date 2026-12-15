# ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING: an unread typedef body poisons its names

Card discharging `ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING`, registered by
[FQ-44](../fq-44-abi-duplicate-typedef-reading/README.md). Base `9fa66817f`
(the tip of `card/fq-44-abi-duplicate-typedef-reading`, not yet on main);
branch `card/abi-typedef-unread-shape-shadowing`; implementation commit
`f11b0ce39`. This card must land with FQ-44 or after it.

**Increment paragraph.** **ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING** (base
`9fa66817f`, the FQ-44 tip; discharges `ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING`;
gateway rule 12u amended, contract specification C04.1 item 3; Lean
`QCore.DuplicateTypedefReading` extended). The declared-ABI reader
(`legacy_declared_abi.rs`, `read_typedefs`) skipped two kinds of name:
- a name in a typedef body that `read_typedef_declarator` does not recognise
  (`typedef int k_t[4];`, `typedef int (*k_t)[4];`, a declarator list ending in
  punctuation);
- every name but the last of a declarator list.

So a block-scope typedef of such a shape never refused a readable file-scope
recording of the same name. Each name such a body may declare is now recorded
as `TypedefTarget::Unresolved`, which refuses every composition it joins
(`abi-unreadable-declaration`). `unread_typedef_names` finds the names: the
identifier before each declarator's first suffix. It over-approximates where a
`(` could either group or open a parameter list, and it skips attribute,
`typeof` and alignment groups and array bounds. The change only withdraws. I
ran a declared-ABI census over all 1,393 preprocessed Fluent Bit `046accf6`
units (1,388 with rows, 500,423 rows, `cycle19-resource-contracts.json`), base
`9fa66817f` against the card. No row moves. A lexical count finds such a body
in 994 units (1,484 array typedefs, 93 declarator lists), but none of them
shadows a name that a measured declaration reads.

## 1. Check before building

At the base, `read_typedefs` still ran `let Some((name, resolved)) =
read_typedef_declarator(slice) else { continue; }`, and the comment on
`read_typedef_declarator` still said a `None` "leaves the name absent from the
map". A `typedef int k_count[4];` inside a function body beside a file-scope
`typedef unsigned int k_count;` agreed with a `u32` contract (control rows
fail at the base; see section 4). The follow-up text matches the code.

The plain fall-through also showed a second, related gap. For a declarator
list ending in an identifier (`typedef int k_t, *k_p;`) it records only the
last name, `k_p`, as `Unresolved` and records nothing for `k_t`. The
follow-up's DISCHARGE line covers this: it asks to "record a recognisable name
of an unrecognised typedef shape as Unresolved". This card fixes both gaps the
same way.

## 2. What changed

- `crates/qcore-c-gateway/src/legacy_declared_abi.rs`:
  - `read_typedefs` keeps a recognised reading as before. For a body answered
    `None` or `Unresolved`, it records the read name (if any) and every name
    from `unread_typedef_names` as `TypedefTarget::Unresolved`.
  - `unread_typedef_names` is new, with its helpers `declarator_names`,
    `is_typedef_keyword` and `NAMELESS_GROUP_INTRODUCERS`. It works in three
    steps:
    1. It drops groups that declare nothing: `__attribute__`, `asm`,
       `__declspec`, `_Alignas`/`alignas`, `typeof`, `_Atomic(...)`.
    2. It skips an aggregate body.
    3. It splits at top-level commas. In each declarator it takes the
       identifier standing before the first suffix: `[`, a parameter list, or
       the `)` that closes a grouping.

    A `(` followed by `*`, `^`, `(` or an attribute is a grouping. One
    followed by a type keyword, `)` or `...` is a parameter list. Any other
    `(` is read both ways: the word before it is recorded and the scan
    continues inside. Type keywords are never recorded. If a group does not
    close, every identifier of the body is recorded. The finder only
    over-approximates. An extra name is an extra refusal, never an admission.
  - Doc comments on `read_typedefs` and `read_typedef_declarator` are updated.
- `crates/qcore-c-gateway/tests/loader_abi.rs`: seven admission-table rows,
  and the `read_shadowed` vector table replayed inside the existing
  `duplicate_typedef_reading_decision_vectors_hold`. One harness must exercise
  every table of the file.
- `crates/qcore-c-gateway/tests/vectors/duplicate_typedef_reading.vectors.json`:
  new table `read_shadowed`, 9 rows. Generated
  `proof/QCore/Vectors/DuplicateTypedefReadingVectors.lean`.
- `proof/QCore/DuplicateTypedefReading.lean`: model and 7 theorems (section 3).
  `proof/AuditDuplicateTypedefReading.lean`: 9 more `#print axioms` lines.
- `docs/agents/rules/12u.md`: amendment paragraph and summary. Regenerated
  `docs/agents/gateway.md` and `docs/agents/README.md`.
- `docs/QCORE_CONTRACT_SPEC_r0_3.md` C04.1 item 3: one sentence appended to the
  duplicate-typedef bullet.

The one change under `crates/*/src` is the semantic narrowing above. It is not
an extraction. Nothing changed under `compiler/src`.

## 3. Theorems (`QCore.DuplicateTypedefReading`, 7 added, 19 in total)

The model adds three definitions:
- `Body`: a recognised resolved recording, or an unrecognised body.
- `record` (the card) and `recordBase` (before the card): an unrecognised body
  becomes `.unread`, or is dropped.
- `readName`: a single recording is its own reading unless it is unread; more
  than one recording go through `compose`.

The theorems:
- `an_unread_reading_refuses`: any unread recording makes `readName` `none`.
- `record_keeps_an_unrecognised_body`: an unrecognised body leaves `.unread`
  in the recordings.
- `an_unrecognised_recording_refuses`: the card's statement. A name with any
  unrecognised body is never read.
- `a_recognised_list_reads_as_before`: without an unrecognised body,
  `record = recordBase`.
- `recording_only_withdraws`: every reading given now was given before. The
  change moves only toward refusal.
- `read_shadowed_refuses_every_unrecognised_shadow` and
  `read_shadowed_keeps_the_plain_reading`: the decision table the binding
  replays. The second shows the refusal is not vacuous.

Vectors: `read_shadowed_vectors_hold` and `read_shadowed_vectors_count` (9).
The module uses only `propext` and `Quot.sound` and has no project axioms.

## 4. Rust binding and controls

`duplicate_typedef_reading_decision_vectors_hold` now also calls
`assert_read_shadowed`. Each row writes:
- a file-scope `k_t`, which is `__builtin_va_list`, `unsigned int`, or the
  unread `int * const *`;
- optionally a block-scope `typedef int k_t[4];` or
  `typedef int k_t, *k_other;`.

The census then runs against a `va_list` contract and a `u32` contract. A
refusal must be `abi-unreadable-declaration` under both.

Admission-table rows:
- Refusals (`abi-unreadable-declaration`): a block-scope array typedef; a
  block-scope pointer-to-array typedef; the first name of a block-scope
  declarator list; a name inside a list ending in punctuation, after an
  untagged aggregate body.
- Agreements (precision controls):
  - the file-scope reading alone;
  - unrecognised typedefs of other names that use `k_count` as element type;
  - an attributed array typedef whose element is `k_count`.

These controls show that names in specifiers, bounds and attributes are not
poisoned.

With the base reader in place, the same test file fails on the vector row
`va_list_beside_array_typedef` and the block-scope array row
(`private/` log, section 9). The controls therefore detect the defect.

## 5. Measurement

The method is FQ-44's (preprocessed units, the `declared_abi_census` example),
widened to every unit. FQ-44's sweep kept only the 1,036 units with a
duplicate typedef. That filter cannot see this card's shapes, whose last token
is not a name. All 1,393 C units of
`private/fb-046accf6/fluent-bit-clang-production/compile_commands.json` were
preprocessed with their own commands. FQ-44's 1,036 outputs were reused, and
the other 357 were preprocessed fresh.

The example was built once from the base source and once from the card's
source. It ran over every unit with `cycle19-resource-contracts.json`. 1,388
units produce rows. The evidence is in
[evidence/census-moves.json](evidence/census-moves.json).

| outcome | base | tip |
| --- | ---: | ---: |
| agreed | 478,173 | 478,173 |
| withdrawn: abi-unreadable-declaration | 7,355 | 7,355 |
| withdrawn: arity / parameter / return / ambiguous | 1,625 / 958 / 763 / 4 | unchanged |
| undeclared | 11,545 | 11,545 |

No row moves, so no function is listed. The shapes are common: a lexical count
finds 1,484 array-typedef bodies and 93 declarator-list bodies in 994 units.
Examples are glibc's `typedef long int __jmp_buf[8];`, miniz's
compile-time asserts
`typedef unsigned char mz_validate_uint16[sizeof(mz_uint16) == 2 ? 1 : -1];`,
and WAMR's struct lists. None of these bodies declares a name that a
contracted declaration reads through a readable recording. Because no
verdict-facing declaration moves, no route run is owed.

## 6. What stays open

Nothing for this follow-up. The reader still does not separate block scope
from file scope. Every shadowing is read as a disagreement and refuses, which
is the fail-closed direction FQ-44 documented. Scoping the reader would be a
precision change, which no measured row needs, so this card registers no new
follow-up for it.

## 7. Findings

- `apply_amendments.py --check` on this branch refuses the retirement: `no
  registered follow-up has this id`. FQ-44's amendments register the id, and
  they are not yet applied to the matrix. I applied FQ-44's file to a scratch
  copy of `docs/` and `scripts/` and checked this card's file against it with
  `--root`. It is valid and would write `wave-48-part14.md` and the matrix.
  The integrator must apply FQ-44's amendments first.
- The LLP64 fixture scan counts one hazard in `loader_abi.rs`. It is the
  `unsigned long` in
  `the_production_entry_point_and_the_certificate_agree_with_the_census`,
  which predates the card and which FQ-44 also recorded. This card's rows add
  none.
- `declared_type_id` (rule 11y's identity) shares `read_typedefs`, so it now
  also refuses a name an unread body declares. That is fail-closed and was not
  measured separately.

## 8. Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_declared_abi.rs` (`read_typedefs` and the
  code just after `exact_reading`)
- `crates/qcore-c-gateway/tests/loader_abi.rs` (the ROWS table after FQ-44's
  rows, and the FQ-44 vector test)
- `docs/agents/rules/12u.md`
- `docs/QCORE_CONTRACT_SPEC_r0_3.md` (C04.1 item 3)
- these generated files: `docs/agents/gateway.md`, `docs/agents/README.md` and
  `docs/reports/INDEX.md`

## 9. Gates

Logs are under the worktree's `private/`.

| command | exit | counts / log |
| --- | ---: | --- |
| `gate_slot.py lean -- gate_lean.py --module QCore.DuplicateTypedefReading --module …Vectors --audit AuditDuplicateTypedefReading.lean` | 0 | 2 targets, 1 audit, 23 `#print axioms`; `private/lean-module.log` |
| `cargo test -p qcore-c-gateway --test loader_abi` | 0 | 19 passed; `private/loader_abi.log` |
| same, with the base reader swapped in (control check) | 101 | 2 failed (vector row, table row) as intended |
| targeted suites (`abi_enum_const_pp`, `cg26_variadics`, `clang_gap_phase4`, `libc_gap_declarations`, `loader_abi`, `va_loop_pointer_arg`) | 0 | 12 / 22 / 36 / 16 / 19 / 10 passed; `private/targeted.log` |
| `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | `private/win-clippy.log` |
| `cargo fmt --all -- --check` | 0 | |
| `gateway_verdicts.py check --base 9fa66817f` | 0 | 25 locks, 322 suites |
| `gen_decision_vectors.py --check`, `gen_rule_docs.py --check`, `gen_lean_roots.py --check` | 0 | |
| LLP64 fixture scan over changed tests | 1 | 1 counted, pre-existing (section 7) |
| `apply_amendments.py … --check` (this branch) | 1 | id registered only by FQ-44's unapplied amendments (section 7) |
| `apply_amendments.py --root <scratch with FQ-44 applied> … --check` | 0 | valid |
| `gate_slot.py lean -- check_lean_audits.py` | 0 | 669 audits; `private/lean-audits.log` |
| `gate_scope.py --base 9fa66817f` (scoped, at `7a8f4dd85`) | 0 | 8 steps: submodules, fmt, clippy, lean 1 audit, python 933 tests, rust suite 777 units / 11,256 passed / 0 failed / 25 ignored, both reevaluation probes; `private/gate/gate.json` |
