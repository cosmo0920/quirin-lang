# FQ-12: rule W44 reads a member actual through a struct-alias base

Card FQ-12 (Batch D of the follow-up queue; triaged by
[FT-4](../ft-4-followup-triage/README.md), row 23), discharging
`CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL`. Base `bfdd25118`; branch
`card/fq-12-cg10-w44-typedef-defining-base-actual`. Prediction committed first
([PREDICTION.md](PREDICTION.md), `effcd4426`). Measured tip `1392538d8`.

**Increment paragraph.** **FQ-12** (base `bfdd25118`, discharges
`CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL`; gateway rule 61a, Lean
`QCore.TypedefAliasActual`). Rule W44's pointer-read recogniser asked only the
shared declaration reader, which answers `Opaque` for a typedef that defines
its struct, so `rd_kafka_gzip_compress(msetw->msetw_rkb, …)` with the formal
`rd_kafka_msgset_writer_t *msetw` kept the gate's refusal. Rule 61a reads such a
base as its `struct TAG *` spelling for W44's `B->F` pointer read, where every
typedef of the alias names one non-union struct, the base is declared exactly
once as exactly `A * B`, the shared reader answered `Opaque` and `F` is a
pointer member, and only at positions that admit a read; every later W44
obligation is unchanged. The struct is read by rule 61's table or, where the
shared record reader refused the body (the writer's nested
`struct { … } msetw_firstmsg;`), by rule 61a (2): one `struct TAG { … }`
definition and a top-level `T * F ;` whose name the body spells once. Opt-in
`current --monkey-linked` over Fluent Bit `046accf6` (base `bfdd25118` → tip
`1392538d8`): 1,163 / 7 / 3,613 / 21 → 1,166 / 7 / 3,610 / 21, exactly
`rd_kafka_msgset_writer_compress_{gzip,lz4,snappy}` Unknown → Safe, no
Safe → non-Safe move, no new Unsafe; 37 Unknown rows re-attributed; access
leaves 8,755 → 8,746. A keyword-spelled base of such a struct stays refused
(`CG10-W44-NESTED-RECORD-KEYWORD-BASE`).

## 1. Check before building

`git log --oneline bfdd25118 --grep CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL` is
empty, and the only code mention at the base was the pinning test
`a_writer_base_spelled_through_a_defining_typedef_keeps_w44s_refusal`
(`Unknown`). The matrix entry (recorded by CG10-OWNED-OUT-PARAMETER-MEMBER-SLOT)
says what the triage says. The cause was read in the code:
`legacy_call_argument_access::pointer_read`'s `B->F` arm required
`DeclaredType::RecordPointer` from `FunctionTypes::declared_type`, and the
shared classifier answers `Opaque` for `TypedefTarget::Aggregate` by design
(card ABI-TYPEDEF-ADDRESS-OF-MEMBER). Rule 61 already reads such an alias
(`TypedAccessModel::struct_alias_tag`), but for O04-B08's aggregate store and
for owned locals only. The first measurement (section 5) showed a second
cause the follow-up did not name: the writer's body holds a nested
`struct { size_t of; int64_t timestamp; } msetw_firstmsg;`, and
`record_body_refusal` refuses any body containing `{`, so the struct is
incomplete for both spellings (a probe fixture with that member was `Unknown`
through `nw_t *` and through `struct nw_s *`). Rule 61a (2) reads that case.

## 2. What changed

| file | change |
|---|---|
| `crates/qcore-c-gateway/src/typedef_alias_actual.rs` (new) | `AliasBaseFacts` / `admits` (six facts), `AliasBases::read` (per function: formal groups and body statements spelled exactly `A * NAME`; uniqueness by the shared reader's `unique_local_names` over the formal groups written as declarations ahead of the body; a name a parenthesised formal group mentions is never read), `tag_for_member`, `EMPTY`; (2) `PartialRecords` (one pass over the unit's tokens, only for aliases rule 61's table refused: every file-scope `typedef` statement declaring the alias must be exactly `typedef struct TAG A` or `typedef struct TAG { … } A`, one `TAG`; exactly one `struct TAG { … }` and no `union TAG { … }`), `top_level_pointer_members`; unit tests and the `decision-vectors/1` binding |
| `crates/qcore-c-gateway/src/legacy_call_argument_access.rs` | `recognise` and `pointer_read` take the table; the `B->F` arm falls back to it when the shared type is not `RecordPointer`; `candidate_arguments` passes the table only where `Position::admits` (a release keeps MEMBER-RELEASE-UNTYPED-BASE's typed route), rule 12k's `reclassified_with_borrowed_actuals` passes it (it reads every actual as a `Borrowed` one); a unit test |
| `crates/qcore-c-gateway/src/legacy_c.rs` | `Parser::alias_bases`, read by `alias_bases()` from the same token ranges as `collection_types` |
| `crates/qcore-c-gateway/src/legacy_probe_state.rs`, `tests/unit/legacy_probe_state.rs` | the new field classified `FunctionFact` |
| `crates/qcore-c-gateway/src/lib.rs` | module registration |
| `crates/qcore-c-gateway/tests/typedef_alias_actual.rs` (new), `tests/locks/typedef_alias_actual.verdicts.lock` (new) | held-out fixtures over the production `libc/memory.qv` and `librdkafka/compress_out.qv`: 5 accepted, 5 refused, 4 controls, verdict-locked (14 cases) |
| `crates/qcore-c-gateway/tests/owned_out_member_slot.rs` | the pinned residual case removed and pointed at the locked suite (it moves `Unknown -> Safe` by design; moving it avoids flipping an unlocked pin, user decision 3) |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | rule 61a enrolled: `typedef-alias-actual-released-base`, `typedef-alias-actual-custody-position` |
| `crates/qcore-c-gateway/tests/vectors/typedef_alias_actual.vectors.json` (new) | 64 decision rows |
| `proof/QCore/TypedefAliasActual.lean`, `proof/AuditTypedefAliasActual.lean`, `proof/QCore/Vectors/TypedefAliasActualVectors.lean` (new; generated vectors), `proof/QCore.lean` (generated) | Lean parity |
| `docs/agents/rules/61a.md` (new), `docs/agents/gateway.md`, `docs/agents/README.md` (generated) | the rule |

`crates/*/src` changes are a new reading (a precision fix), not an extraction.
`typed_field_access.rs` (digest-pinned) is not edited, and the shared reader's
answers are unchanged for every consumer.

## 3. Theorems (`QCore.TypedefAliasActual`, audited in `AuditTypedefAliasActual.lean`)

* `a_missing_fact_never_admits`, `every_fact_holds_when_admitted`: the decision
  is the conjunction of the six facts.
* `an_admitted_base_reads_as_its_keyword_spelling`: under an agreeing alias
  naming `t` (rule 61's `aliasHead`), the recogniser's shape for the alias
  spelling equals the shape for `struct t *` (through
  `QCore.TypedefAggregateBase.an_admitted_local_is_the_struct_pointer`).
* `the_obligation_is_the_keyword_spellings`: the base enters W44's typed-read
  bases (`Shape.bases`) and second-obligation bases (`Shape.pointerBases`)
  exactly when the member is a pointer member, as for the keyword spelling.
* `a_refused_alias_keeps_the_refusal`, `a_non_pointer_member_keeps_the_refusal`,
  `a_refused_reading_is_never_a_candidate`: every refused reading is
  `Shape.refused`, never a `QCore.CallArgumentAccess` candidate.
* `a_non_admitting_position_reads_no_alias`: a custody, excess or uncontracted
  position is given no table.
* (2) `a_read_member_is_the_designated_pointer`: when the body spells `F` once
  and that declaration is a top-level `T * F`, every member answering to `F`
  (a nested anonymous member's included, C11 6.7.2.1p13) is that pointer;
  `a_name_spelled_twice_is_never_read`, `a_nested_member_is_never_read`.
* `QCore.Vectors.TypedefAliasActualVectors.admits_vectors_hold`: the 64 shared
  rows, bound to Rust by `typedef_alias_actual::tests::decision_vectors_hold`.

11 module theorems plus the vectors theorem; no `sorry`, no project axiom (the
standard `propext`, `Classical.choice`, `Quot.sound` only).

## 4. Controls (`tests/typedef_alias_actual.rs`, locked)

The fixture writer mirrors upstream, nested `msetw_firstmsg` member included.
Accepted (`Safe`): the gzip, snappy and lz4 calls through a formal
`rd_kafka_msgset_writer_t *msetw` (without the bodies' `comp_level` chain
declarations), a completely read defining alias (`flat_t`), a local
`rd_kafka_msgset_writer_t *w = opaque;`, and a forward plus defining alias
pair. Refused (`Unknown`, the gate's text): a `const`
qualified declaration, a union alias, a pointer alias, a base redeclared in an
inner scope (also `local declaration may shadow a formal resource identity`),
an uncontracted callee. Controls: the keyword spelling of the gzip call
(`Unknown`: the record reader refuses the nested body and rule 61a reads no
keyword spelling, the registered remainder); `free(msetw->msetw_rkb)` through the alias and through the keyword
(`Safe` both: MEMBER-RELEASE-UNTYPED-BASE, unchanged, because rule 61a gives a
release position no table); a base this body allocated and released
(`Unknown`, `UnknownAlias { variable: "w" }`: W43's typed read still decides).
Unit tests read the partial struct's top-level pointer member and refuse a
scalar, a nested or anonymous member, a name spelled twice, a qualified or
two-star member, two definitions, a union of the tag, a disagreeing alias and
a multi-declarator typedef. Adversarial (`adversarial_never_safe`): a released alias base at a `Borrowed`
position and an alias base's member at a consuming position, each never
`Safe`.

The prediction expected the lz4 shape to stay refused on its scalar `?:`
actual; the fixture shows that actual is read by rule 10k's typed actual
(Clang's types), so the `msetw_rkb` actual was lz4's only blocker too.

## 5. Measurement (opt-in `current --monkey-linked`, Fluent Bit `046accf6`)

Runs, binaries and digests: [evidence/runs.md](evidence/runs.md).

| side | Safe / Pending / Unknown / Unsafe | access rows / alone / leaves |
|---|---|---|
| base `bfdd25118` | 1,163 / 7 / 3,613 / 21 | 2,078 / 228 / 8,755 |
| tip 1 `2c7f8cad0` (rule 61a (1)) | 1,163 / 7 / 3,613 / 21 | 2,078 / 228 / 8,753 |
| tip 2 `1392538d8` (rule 61a (1)+(2)) | 1,166 / 7 / 3,610 / 21 | 2,075 / 225 / 8,746 |

**Three moves, every one Unknown → Safe**
([evidence/moved-rows-base-tip2.jsonl](evidence/moved-rows-base-tip2.jsonl)),
each from exactly one base leaf, the gate's refusal at the compressor call:
`rd_kafka_msgset_writer_compress_gzip` (line 20127), `_lz4` (20173), `_snappy`
(20163) of `rdkafka_msgset_writer.c`, each resting on its pinned declaration
(`rd_kafka_gzip_compress`, `rd_kafka_lz4_compress`,
`rd_kafka_snappy_compress_slice`; trusted, CG10-OOM-DECLARATIONS-UNVALIDATED).
This is the follow-up's first measure and the prediction's gzip and snappy;
lz4 was predicted to stay (its `?:` actual), and does not: rule 10k reads it.
The `comp_level` chain declarations of gzip and lz4 left no leaf. Safe rows on
a declared assumption 559 → 562. **No Safe → non-Safe move, no new Unsafe, no
Pending moved.**

**37 rows change and stay Unknown**
([evidence/changed-rows-base-tip2.txt](evidence/changed-rows-base-tip2.txt)),
re-attributions only: 55 leaves go and 7 come. The leaves that go: 45
`unresolved resource identity` leaves left by the binding poison of a
statement the gate refused (`rd_kafka_cert_destroy`'s `cert`,
`rd_list_copy_preallocated0`'s `dst`, `rd_kafka_JoinGroupRequest`'s `rkas`,
…), 6 gate leaves whose statements are now read, 3 `interior-borrow-ended`
and 1 branch-condition leaf; the leaves that come are
the next refusal on the same statement or path: four `call to uncontracted
function` (`rd_kafka_mock_handle_ShareFetch`), two `unresolved resource
identity` (`unittest_member_metadata_serdes`,
`rd_kafka_topic_partition_list_update`), one `retention-undecided`
(`rd_kafka_metadata_copy_internal`). Tip 1 alone changed 16 such rows and
moved none ([evidence/changed-rows-base-tip1.txt](evidence/changed-rows-base-tip1.txt)).

Pinned-route parity (`quirin-audit measure --declared`) was not run; the card
measured on the opt-in route the follow-up names.

## 6. What stays open

* **CG10-W44-NESTED-RECORD-KEYWORD-BASE** (new): rule 61a (2) reads a struct
  the shared record reader refused only through an alias spelling; the same
  struct through `struct TAG *` keeps the gate's refusal (the locked
  `keyword_spelling_gzip` control). Not measured on the corpus. Extending the
  reading to keyword spellings, or teaching the shared record reader nested
  named members, is its own card (the shared reader's bytes are digest-pinned).
* `CG10-OOM-DECLARATIONS-UNVALIDATED` still owns the three compressor
  declarations the moved rows rest on.

## 7. Findings

* The follow-up's stated cause was half the story: besides the alias, the
  writer's nested anonymous-struct member makes the shared record reader refuse
  the whole struct. Rule 61a (1) alone moved nothing (tip 1).
* `free(msetw->msetw_rkb)` through the alias was already `Safe` at the base
  (MEMBER-RELEASE-UNTYPED-BASE); rule 61a gives release positions no table so
  that route is unchanged.
* The pinned residual test of CG10-OWNED-OUT-PARAMETER-MEMBER-SLOT lived in an
  unlocked legacy suite; its expected verdict flips by design, so the case
  moved into this card's locked suite rather than flipping an unlocked pin
  (user decision 3).

## 8. Files likely to conflict

`crates/qcore-c-gateway/src/legacy_call_argument_access.rs` (the `recognise`
signature), `legacy_c.rs` (Parser fields), `legacy_probe_state.rs`
(`PARSER_FIELDS`), `tests/fixtures/adversarial_never_safe.json`,
`tests/support/rule_entry_points.rs`, and the generated `docs/agents/gateway.md`,
`docs/agents/README.md`, `proof/QCore.lean`, `docs/reports/INDEX.md`.

## 9. Gate

Scoped card gate on `1392538d8` (`sh private/toolchain/env.sh python3
scripts/gate_scope.py --base bfdd25118 --out private/gate-3`, exit 1 on the
Python step only; logs under this worktree's `private/gate-3/`):

| step | exit | counts |
|---|---:|---|
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean (`scripts/check_lean_audits.py`, proof root changed: all) | 0 | 654 audits |
| Python (`python3 -m unittest discover -s scripts/tests`) | 1 | 922 tests, 1 failure: the report index, stale until this report's commit |
| Python rerun after the report commit `eecd07b73` | 0 | 922 tests OK (`private/fq12/python-rerun.log`) |
| Rust suite (`scripts/run_test_binaries.py`) | 0 | 761 units / 807 summaries, 11,092 passed, 0 failed, 25 ignored |
| `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |

Also: Windows-target Clippy (`CARGO_TARGET_DIR=private/win-target cargo clippy
--locked --offline -p qcore-c-gateway --all-targets --target
x86_64-pc-windows-msvc -- -D warnings`) exit 0 on the tip's code
(`private/fq12/clippy-win2.log`); the LLP64 fixture scan over the changed tests
exit 0, 0 counted; `python3 scripts/gateway_verdicts.py check --base
bfdd25118` exit 0 (7 locks, 310 suites); `python3 scripts/apply_amendments.py
… --check` exit 0; `scripts/check_report_hygiene.py` passed. Earlier gate
attempts `private/gate-1` and `private/gate-2` were stopped (by their PIDs)
when the tree moved under them; neither is evidence.

## Integration fix (FL-05 cast boundary)

On `integrate/fq3` (tip `dd17d6893`) FL-05's locked control "union-pointer cast
refuses (rule 10w boundary)", `int w(t_t *t) { d_len((mtx_t *)t->data); return 0; }`,
became `Safe`. So did the next control, `d_len((int *)t->next)` (a
`punned-view`). FQ-12 had branched before FL-05 landed, so its own gate never
ran these controls.

**Attribution.** The `B->F` arm of `pointer_read` (rule 61a) is reached
through hook H-U (rule 12h (3), `legacy_cast_semantics.rs`,
`uncast_value_statement`), not through rule 12k. The statement is first
refused: the lexical recogniser answers `Cast`, and the typed actual reader
refuses the `union` pointee under rule 10k's FL-05 amendment. H-U is asked
last. Its table removes an identity-preserving view of a member-chain place at
a call actual (round 3's `place_view_at_actual`, which includes a
`punned-view` and any pointee), and lowers the uncast `d_len(t->data)`. Before
FQ-12 that lowering refused, because `t_t *t` was `Opaque` to the lexical
reader and the uncast tokens match no Clang node. Rule 61a then read `t->data`
as `struct t *`, so H-U admitted the statement. FL-05's cast boundary, which
rule 10k's typed reader enforces, was bypassed because H-U applies its own,
wider table.

**Fix.** `uncast_value_statement` lowers the uncast statement with no
alias-spelled base: the function's `AliasBases` are taken for the lowering and
the tail widening, then restored. Rule 61a reads the actual only as spelled.
H-U0 and its return form (rule 15z) are not changed. They only replace a call
that was already admitted, and its cast was already decided by its own route.
Lean: `QCore.TypedefAliasActual.aliasIn`, with
`an_uncast_statement_reads_no_alias` and
`a_spelled_statement_reads_the_positions_alias` (both audited). The decision
vectors are unchanged. The amendment is recorded in rule 61a (3).

**Controls** (`tests/typedef_alias_actual.rs`, locked, 15 → 18 cases), with
FL-05's fixture contracts:

- `cast_union_pointee_alias_base_refused` is `Unknown` with the gate's text.
- `cast_punned_view_alias_base_refused` is `Unknown` with the gate's text.
- `cast_union_pointee_keyword_base` is `Safe`, pinned as measured.

Without the fix, the first two fail
(`a_cast_the_typed_actual_refuses_is_never_read_through_the_alias` and
`verdict_lock_matches`). FL-05's lock is unchanged and passes as pinned.

**The keyword spelling is a divergence.** The fix does not close it. With
`struct t *t`, `d_len((mtx_t *)t->data)` and `d_len((int *)t->next)` are `Safe`
on `main` (`31a4bc13c`) and on this branch. H-U removes the view and W44 reads
`struct t *` directly. That is rule 12h (3) as written, which admits
`punned-view`s at a value position. So FL-05's controls refused only because
their base was alias-spelled. Rule 10k's FL-05 boundary binds the typed
reader, not H-U. Making the two spellings agree on `Unknown` would mean
narrowing rule 12h's `place_view_at_actual` (and `QCore.CastActualPlace`,
`PLACE_VIEW_VECTORS`) to FL-05's table. That is a main-side change with
unmeasured corpus effect. It is left to the integrator, and is not tracked
by this paragraph.

**Checks** (targeted, on the fix's tree):

| check | exit | result |
|---|---:|---|
| `cargo test -p qcore-c-gateway`, four suites | 0 | `fl_05_typed_actual_cast_sizeof` 6/6, `typedef_alias_actual` 8/8, `adversarial_never_safe` 6/6, `libc_reading_site_evidence` 6/6 |
| `gateway_verdicts.py check --base 31a4bc13c` | 0 | 16 locks, 315 suites |
| `gate_lean.py` (`QCore.TypedefAliasActual`, its vectors, `AuditTypedefAliasActual.lean`; then `QCore`) | 0 | 2 targets + 1 audit; root 1 target |
| `gen_decision_vectors.py --check` | 0 | 27 vector files |
| `gen_rule_docs.py --check` | 0 | 311 rule files |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy -p qcore-c-gateway --lib --test typedef_alias_actual -- -D warnings` | 0 | |
| LLP64 fixture scan over the changed tests | 0 | 0 counted |

The corpus was not re-measured. FQ-12's three measured rows hold no cast, so
the fix does not reach them.
