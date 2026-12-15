# FQ-56: LOADER-ABI-MODES-CORPUS-PROPERTY

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `24d4db098`, branch `card/fq-56-loader-abi-modes-corpus-property`.
Follow-up `LOADER-ABI-MODES-CORPUS-PROPERTY` (source
[stability-reeval-2](../archive/language-and-tooling/stability-reeval-2/README.md);
triage FT-1 Batch M, effort S, area gateway, no `depends_on`).

## Increment paragraph

**FQ-56 LOADER-ABI-MODES-CORPUS-PROPERTY** (2026-12-15; base `24d4db098`). Constraint 8's mode gate admitted every refinement inside one custody duty, sound only because every derivable comparison in the pinned corpus measured a nullability refinement. A re-run census over the current corpus (every provider crate's resource view plus `contract/profiles`, 433 of 981 planned unit/environment pairs, every library but `fluent_bit` complete) finds that premise **broken today**: 8 compared rows in 7 units differ inside one duty in something other than nullability (`cio_chunk_unlock`, `cio_file_native_resize`, `flb_oauth2_invalidate_token` declared `resource_borrowed` where W4 derives `Owned{nonnull}`; `yyjson_doc_get_root`, `ctr_id_get_buf`, `ctr_resource_span_get_resource` declared a `Derived` result where W4 derives none). The gate now decides the property: `mode_withdrawal` withdraws with `mode-refinement-contradiction` on any parameter or result mode difference that survives erasing nullability, and still admits a nullability-only difference. Lean `QCore.DeclaredModeAgreement` gains `decision` and 17 audited theorems, among them `an_admitted_pair_differs_in_nullability_only`, bound to Rust by a gate-domain checksum. Verdict movement is towards `Unknown` only, and measured as none: the census's withdrawn names have no in-unit call site except one in `flb_pack.c`, whose caller is already `Unknown`, and a base/tip reproduction over the four affected unit groups (4,835 functions) moves no status. Follow-ups `REFUTATION-MODE-REFINEMENT`, `LOADER-ABI-MODES-REFINEMENT-ORDERING` and `LOADER-ABI-MODES-CENSUS-REMAINDER` are registered; the follow-up is retired. ([report](../../reports/fq-56-loader-abi-modes-corpus-property/README.md))

## 1. Check before building

`git log --oneline 24d4db098 --grep LOADER-ABI-MODES-CORPUS-PROPERTY` is
empty, and the entry was open in `docs/reviews/r0_3/acceptance_matrix.json`
`named_followups` with the triage's text. At base, constraint 8
(`docs/agents/rules/8.md`) said the mode gate "deliberately does **not**
withdraw on a refinement inside one duty ... because every derivable
comparison in the pinned corpus is a nullability refinement", and the code
agreed: `ModeAgreement::read` in
`crates/qcore-c-gateway/src/legacy_declared_modes.rs` withdrew only on
`mode_contradiction` (the duty inequality) and filed every other difference as
`ModeOutcome::Disagreed`. The last published census of that property was card
LOADER-ABI-MODES's (185 pinned units, 12 modules, 31 declarations: 113
`disagreed` rows, all `rd_free`/`mk_mem_free`/`flb_free` nullability). The
contract corpus has grown since (166 manifest modules, 22 provider crates), so
the property was unmeasured, not discharged. The follow-up was open and in
scope.

## 2. The census, stated before any verdict was measured

**Method.** The production decision (`declared_mode_census`, now also
printing both mode vectors per compared row), release build, over every unit
of the two pinned compile databases (Fluent Bit `66910c10a4d7`, 1,415 entries;
Monkey, 142), each preprocessed with its own compile command plus `-E -P`
(the analyzer's own flags). 1,532 units; 27 fail to preprocess (LuaJIT's
generated `lj_*def.h`/`buildvm` headers, three bison/flex parsers,
`fluent-bit.c`, `flb_dump.c`). Contracts: one environment per audited library
of `contract/profiles/fluent-bit/library-providers.json` (its provider closure,
every crate's `resource_view`), one per remaining provider crate (with libc),
and `contract/profiles/libevent-core`'s module beside Monkey's — every
resource-contract module the provider crates and profiles ship. Each unit runs
under its own library's environment; a provider-crate environment runs every
unit that defines one of its names. A unit that defines no contracted name is
`undefined` by construction (the census entry point's exact short-circuit), so
only the 981 (environment, unit) pairs whose text defines a contracted name
were planned.

**Coverage.** 433 of the 981 pairs ran to completion: every pair of every
environment except `lib-fluent_bit` (90 of 638). The census was stopped there
because it held two audit slots, and so every queued Rust suite on the host,
for over two hours; the remaining 548 `lib-fluent_bit` pairs are named in
`LOADER-ABI-MODES-CENSUS-REMAINDER`. Each finished pair is exact.

**Result: the property no longer holds.** Compared rows (after the change, so a
non-nullability refinement reads `contradicted`):

| outcome | rows | what |
|---|---|---|
| `agreed` | 2,650 | 133 distinct names |
| `disagreed`, modes differ | 241 | every one a nullability refinement: `mk_mem_free` 138, `rd_free` 83, `flb_free` 10, nine other releases/allocators once each (`rd_kafka_mem_free`, `rd_kafka_mem_calloc`'s result, `cmt_*_destroy`, `ctr_*_destroy`, ...) |
| `disagreed`, modes equal | 76 | a clause beside the modes differs (`flb_task_users_inc` 59, `flb_vector*` 15, `mz_*Init` 2); outside both relations |
| **`contradicted: mode-refinement-contradiction`** | **8** | below |
| `contradicted`, duty | 0 | — |

The eight rows that break constraint 8's premise:

| name | units | declared | W4 derives |
|---|---|---|---|
| `cio_chunk_unlock` | `lib/chunkio/src/cio_chunk.c` | `[Borrowed]` | `[Owned{nonnull}]` |
| `cio_file_native_resize` | `lib/chunkio/src/cio_file_unix.c` | `[Borrowed, Borrowed]` | `[Owned{nonnull}, Borrowed]` |
| `flb_oauth2_invalidate_token` | `src/flb_oauth2.c` | `[Borrowed]` | `[Owned{nonnull}]` |
| `yyjson_doc_get_root` | `yyjson.c`, `flb_json.c`, `flb_pack.c` | result `Derived{0, Interior, nullable, const_dropped}` | result `None` |
| `ctr_id_get_buf` | `lib/ctraces/src/ctr_id.c` | result `Derived{0, Borrowed, nullable}` | result `None` |
| `ctr_resource_span_get_resource` | `lib/ctraces/src/ctr_resource.c` | result `Derived{0, Borrowed, nullable}` | result `None` |

Two shapes. In the first the body needs the resource live across the call
(`Owned`), which a `Borrowed` declaration does not demand of the caller: a
weaker precondition than the body's, the direction a caller can be wrong
about. In the second the declaration's `Derived` result is the stronger
interface and W4 cannot derive a `Derived` result for these accessors; there
the withdrawal costs precision, not soundness. The gate does not order
refinements (that was `LOADER-ABI-MODES-REFINEMENT`'s stated boundary), so it
withdraws both, fail-closed; the ordering is `LOADER-ABI-MODES-REFINEMENT-ORDERING`.

Archived: [`artifacts/census-compared-rows.tsv.gz`](artifacts/census-compared-rows.tsv.gz)
(every compared row with both mode vectors) and
[`artifacts/census-summary.txt`](artifacts/census-summary.txt).

**Method limits.** The census reads the comparison, not the analysis; it uses
the library-provider environments rather than the legacy
`cycle19-resource-contracts.json` manifest; and, as card LOADER-ABI-MODES
recorded, it applies no `selected_functions` filter, so it is an upper bound
on what a pinned route compares.

## 3. What changed: the corpus property is now the gate's decision

The census settles today's corpus. It does not stop the next contract card
from adding a declaration whose derived summary is, say, a `Stored` with a
different owner index, which the base gate would have admitted silently. The
card therefore turns the property into an enforced check, in the loader
itself (the brief's preferred form, since it moves no current verdict — §2).

**Rust** (`crates/qcore-c-gateway/src/legacy_declared_modes.rs`).

- `ModeRefusal::RefinementContradiction` (`mode-refinement-contradiction`,
  token `refinement`, `StaleEvidence`) joins the closed vocabulary
  (`ALL` has three members).
- `mode_refinement(declared, derived)` erases nullability from every
  parameter and result mode (`without_nullability`,
  `result_without_nullability`: a `Derived` result keeps its base, extent and
  `const_dropped`; `Stored`/`Removed` keep their owner index;
  `Reallocated`/`Removed` results keep their parameter) and reports any
  difference that survives. The parameter half decides nothing across an
  arity difference, like the duty relation's; the result half is always
  decided.
- `mode_withdrawal(declared, derived)` is the gate's whole decision:
  `mode_contradiction` first (its keys and its pinned checksum are
  unchanged), else `RefinementContradiction` when `mode_refinement` holds,
  else nothing. `ModeAgreement::read` now calls it, so a non-nullability
  refinement is withdrawn at every call site in the unit exactly as a duty
  contradiction is (`qcore_mode_withdrawn__refinement__NAME`, an `Unknown`
  call with the reason "... withdrawn against the summary derived from its
  body in this translation unit (mode-refinement-contradiction)"), and the
  defining function keeps its `SummaryConflict`.
- `ModeOutcome::Disagreed` now means a nullability-only difference in the
  modes (or a difference only in a clause beside them).
- `ModeAgreementRow` carries `derived` (the validated summary compared
  against, measurement only) so the census can print both mode vectors.

Only the parameter and result **modes** are compared, as before; the
auxiliary clauses a contract carries beside them (kinds, container effects,
counted users, confined writes, ...) stay outside the relation and a
difference there stays `Disagreed`. The cross-unit refutation table (C06.4,
`legacy_refuted_contract::refutations`) still reads the duty relation only;
registered as `REFUTATION-MODE-REFINEMENT` (§7).

`crates/qcore-c-gateway/src/legacy_c.rs` re-exports `mode_refinement` and
`mode_withdrawal`. `crates/qcore-c-gateway/examples/declared_mode_census.rs`
prints, for every compared row, `modes-equal`/`modes-differ` and both mode
vectors.

**This is a behaviour change under `crates/*/src`**, in the refusing
direction only: a declaration the gate used to admit can now be withdrawn,
and a withdrawal is monotone towards `Unknown` (the existing
`a_withdrawal_never_moves_a_verdict_towards_safe` and Lean
`withdrawal_only_removes` keep holding). Nothing that was withdrawn is
admitted.

**Records.** `docs/agents/rules/8.md` (regenerated into
`docs/agents/gateway.md`) and the contract specification's C04.1 mode-gate
paragraph state the new arm.

## 4. Lean parity (`QCore.DeclaredModeAgreement`)

The model gains `ResultMode.removed` and `ResultMode.derived` (the production
vocabulary's other two results; `resultDuty` maps them to `produced` and
`absent`), `Refusal.refinement`, `eraseParameter`, `eraseResult`,
`refinementAxis` and `decision` (`mode_withdrawal`). `withdrawal` now reads
`decision`. `contradiction` and every theorem about it are unchanged, as is
the duty checksum `1502 + 1000 * 36`.

Theorems added (all audited in `proof/AuditDeclaredModeAgreement.lean`; no
`sorry`, no project axioms, `propext` only):

| theorem | states |
|---|---|
| `parametersContradict_self` | the duty relation is irreflexive on a vector (extracted lemma) |
| `equality_never_withdraws` | `decision k k = none` for every contract |
| `decision_of_contradiction` | the gate refuses at least what the duty relation refuses, with the same key |
| `parameterDuty_eraseParameter`, `resultDuty_eraseResult` | erasing nullability keeps the duty |
| `parametersContradict_map_erase` | the duty relation reads a vector only through its duties |
| `a_nullability_only_difference_never_withdraws` | contracts equal after erasure are admitted (the `rd_kafka_mem_free` precedent, as a theorem) |
| **`an_admitted_pair_differs_in_nullability_only`** | every admitted pair of equal arity is equal after erasing nullability — constraint 8's corpus premise, now a property of the decision |
| `an_owner_index_refinement_withdraws` | an owner index is no duty contradiction, yet the gate withdraws it |
| `a_same_duty_mode_change_withdraws` | `Borrowed`/`Owned`, `Released`/`Consumed`, `Released`/`Stored` withdraw |
| `a_result_refinement_withdraws` | `Owned`/`Reallocated`, a replaced parameter, `None`/`Derived` withdraw |
| `nullability_never_withdraws` | nullability in either direction, at a parameter, at an owned result and at a derived result, is admitted |
| `an_arity_difference_decides_no_parameter_refinement` | the parameter half decides nothing across arity; the result half still does |
| `refinementAxis_symm`, `the_decision_is_symmetric` | the decision is about a pair, not a side |
| `the_gate_domain_is_the_size_it_claims`, `the_gate_checksum_is_pinned` | 144 parameter and 81 result pairs, each coded by refusal key, reduce to `12303 + 100000 * 6674` |

`the_refusal_vocabulary_has_two_members` became
`the_refusal_vocabulary_has_three_members`, and `every_refusal_is_reachable`
now reads `decision` with a third (owner-index) witness. Dependent module
`QCore.MetricTraceContractGaps` builds unchanged.

**Binding.** `the_gate_domain_checksum_matches_the_lean_decision`
(`crates/qcore-c-gateway/tests/loader_abi_modes.rs`) computes the same
checksum from `mode_withdrawal` over the same domain in the same order; the
existing `the_duty_domain_checksum_matches_the_lean_decision` still pins the
duty relation.

## 5. Controls (`crates/qcore-c-gateway/tests/loader_abi_modes.rs`)

- `only_a_nullability_refinement_is_admitted`: nullability pairs at `Owned`,
  `Consumed`, `Out`, `Stored`, `Removed`, an owned result and a derived result
  are admitted; `Borrowed`/`Owned`, `Released`/`Consumed`,
  `Consumed`/`Stored`, `Owned`/`Reallocated`, a replaced parameter,
  `None`/`Derived`, a derived extent and a `const_dropped` mark withdraw with
  `RefinementContradiction`; a duty contradiction keeps its own key in
  preference; an arity difference decides no parameter refinement.
- `a_refinement_inside_one_duty_is_not_a_contradiction` (existing) now also
  asserts the gate withdraws the owner-index pairs and admits the nullability
  pair.
- `a_non_nullability_refinement_is_withdrawn` (positive, end to end): a
  `resource_released(p, nonnull)` declaration whose body hands `p` to a
  `resource_consumed` callee is censused
  `Contradicted(RefinementContradiction)`, the caller's call refuses with
  `mode-refinement-contradiction` and the caller is no longer `Safe`, and
  `m_sink` keeps its `SummaryConflict`.
- `the_faithful_consumed_declaration_is_admitted` (negative): the same body
  declared `resource_consumed(p, nonnull)` is compared and admitted, and the
  caller carries no withdrawal.
- `a_nullability_refinement_is_reported_and_not_withdrawn` (existing) still
  passes: the nullability arm is unchanged.

The fixture constant `AMBIENT_C`'s LP64 arm is now a `concat!` whose
`unsigned long` line carries a reviewed `llp64-scan: allow` (the arm is
`cfg`-gated to non-Windows 64-bit; the raw-token reader these fixtures use does
not expand `__SIZE_TYPE__`). Its bytes are unchanged.

## 6. Verdict movement

**Prediction, made from the census before measuring.** A withdrawal rewrites
call sites *in the defining unit* only; across units the refutation table still
reads the duty relation (`REFUTATION-MODE-REFINEMENT`). Of the seven defining
units, six contain no call site of the withdrawn name beyond its declaration
and definition, and `flb_pack.c` has one, in `pack_json_to_msgpack_yyjson`.
Prediction: no status moves, and if one did it could only move to `Unknown`.

**Measured.** A scratch example (not committed) ran
`analyze_legacy_c_translation_unit` over every function of the affected units,
built once at base `24d4db098` and once at the tip, under the same
environments ([`artifacts/unit-reproduction.txt`](artifacts/unit-reproduction.txt)):

| units | functions | base | tip | moved |
|---|---|---|---|---|
| `cio_file_unix.c`, `cio_chunk.c` (chunkio) | 109 | 27 Safe / 82 Unknown | same | 0 |
| `flb_json.c`, `yyjson.c` (yyjson) | 1,949 | 267 Safe / 1,682 Unknown | same | 0 |
| `ctr_resource.c`, `ctr_id.c` (ctraces) | 1,421 | 109 Safe / 1,312 Unknown | same | 0 |
| `flb_pack.c` (yyjson) | 1,356 | 1,356 Unknown | same | 0 |

`pack_json_to_msgpack_yyjson` is `Unknown` at base already. `flb_oauth2.c`
has no in-unit caller. **No verdict, lock or pinned expectation moves**: the
loader_abi_modes suite passes 24/24 with every existing test unchanged, and
the scoped gate's Python step reports `gateway_verdicts check: OK (25 lock(s),
322 top-level gateway test(s))`. The pinned-route histogram is the
supervisor's full gate's to confirm (the scoped Rust suite did not run, §10).

## 7. What stays open

- `REFUTATION-MODE-REFINEMENT` (registered): the cross-unit refutation table
  (C06.4) still files only a duty contradiction as a refutation, so a
  declaration withdrawn in its defining unit on a non-nullability refinement
  is still applied at call sites in *other* units. Fail-closed in the
  defining unit; the cross-unit half is the same open shape the refinement
  arm closed in-unit.
- `LOADER-ABI-MODES-REFINEMENT-ORDERING` (registered): the eight withdrawals
  above. Three (`Borrowed` declared, `Owned` derived) look like declarations
  weaker than their bodies and want a contract review; three
  (`Derived` declared, `None` derived) are declarations stronger than W4 can
  derive, and recovering them needs an ordering on refinements or a W4
  `Derived` derivation, with Lean parity.
- `LOADER-ABI-MODES-CENSUS-REMAINDER` (registered): 548 of the 638
  `lib-fluent_bit` (environment, unit) pairs and the 27 units that do not
  preprocess were not censused. The enforced check makes the remainder a
  measurement of verdict movement, not of soundness.

## 8. Findings

- **The corpus premise was already false** at base for eight compared rows
  (§2). The base gate admitted them silently; three of them
  (`cio_chunk_unlock`, `cio_file_native_resize`, `flb_oauth2_invalidate_token`)
  declare a weaker precondition than their bodies need. They now withdraw.
  None of them had an in-unit caller whose verdict the admission bought, so
  this was a latent gap rather than a published `Safe` resting on it.
- A census of this family costs a full W4 derivation per defining unit
  (header inlines make ~640 Fluent Bit units "defining"); about 60 s a unit in
  release. Any future census of it should not hold audit slots for hours.
- `ModeOutcome::Disagreed` also covers a difference only in clauses beside the
  modes (76 rows). Neither relation compares those clauses.

## 9. Files likely to conflict

`docs/agents/gateway.md` (generated; regenerate), `docs/reports/INDEX.md`
(generated), `docs/QCORE_CONTRACT_SPEC_r0_3.md` (one C04.1 sentence),
`proof/QCore/DeclaredModeAgreement.lean`, `crates/qcore-c-gateway/tests/loader_abi_modes.rs`.

## 10. Gates

| step | command | exit | notes |
|---|---|---|---|
| targeted Lean | `gate_slot.py lean -- python3 scripts/gate_lean.py --module QCore.DeclaredModeAgreement --module QCore.MetricTraceContractGaps --audit AuditDeclaredModeAgreement.lean` | 0 | no warnings; `private/fq56/lean3.log` |
| targeted Rust | `loader_abi_modes` test binary (short lane) | 0 | 24 passed; `private/fq56/test2.log` |
| fmt | `cargo fmt -p qcore-c-gateway -- --check` | 0 | |
| clippy (Linux) | `gate_slot.py build -- cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` | 0 | `private/fq56/clippy-linux.log` |
| clippy (Windows target) | `CARGO_TARGET_DIR=private/win-target ... cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | `private/fq56/clippy-win.log` |
| LLP64 scan | `git diff --name-only 24d4db098 -- '*tests*' \| python3 .../llp64_fixture_scan.py --stdin` | 0 | 0 counted |
| scoped gate | `sh .../env.sh python3 scripts/gate_scope.py --base 24d4db098 --out private/gate` on `f88168e04` | 143 (stopped) | submodules, fmt 0, Lean 0 (2 targets, 2 audits), clippy 0, Python 0 (933 tests OK; `gateway_verdicts check: OK (25 lock(s), 322 top-level gateway test(s))`). **rust-suite did not start**: queued over an hour (position 2) and stopped per the brief; the supervisor runs it on the merged tip. `private/fq56/gate.log`, `private/gate/` |
| Lean audits | `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | **668** audits passed; `private/fq56/lean-audits.log` |
| amendments | `python3 scripts/apply_amendments.py .../integration-amendments.json --check` | 0 | |
| report hygiene | `python3 scripts/check_report_hygiene.py` | 0 | |
