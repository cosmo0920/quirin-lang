# MEMBER-CLOSURE-DEFINITION-IDENTITY

Remainder of MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL. USER DECISION
2026-12-01: launch this card. Base `e1b96cd04` (r106) with
MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL (`520898a7a`, landing as r116)
merged (`05d04a153`). Fluent Bit 046accf6 (`private/fb-046accf6`). Rule 12n
is amended in place; no new rule id, no provider change, one new Lean module.
The card stops on contracts keyed by definition (section 4).

## 1. Probe

The probe is recorded in [PREDICTION.md](PREDICTION.md), committed before
the semantic commit. In summary:

* **The 12 `log_cb` definitions** are all `static`. Four are in Fluent Bit
  and the tools: `src/flb_storage.c:508`, `src/flb_fstore.c:27`,
  `tests/internal/input_chunk.c:486` and `lib/chunkio/tools/cio.c:185`. The
  other eight are in `lib/chunkio/tests/`. The production compile database
  holds six units that define one: `flb_storage.c` and `flb_fstore.c` twice
  each (two build variants), `tools/cio.c` and `input_chunk.c`. The first
  three bodies log `str` through `flb_error`/`flb_warn`/`flb_info`/
  `flb_debug` and return 0. `tools/cio.c`'s reads `*file` and
  `ctx->options.log_level`, then `printf`s.
* **`flb_log_print` → `cmt.log_cb`.** `src/flb_log.c:1242` calls
  `cmt_counter_inc(config->log->metrics->logs_total_counter, …)`. Its failure
  arm, `lib/cmetrics/src/cmt_counter.c:110`, calls
  `cmt_log_error(counter->cmt, …)`, which goes through `cmt_log_print` to
  `cmt->log_cb` (`cmt_log.c:56`).
* **Stores into `cmt.log_cb`:** no unit stores into it. Its only accesses
  are the reads at `cmt_log.c:40` and `:56`.
* **`cmt.log_cb`'s run set** differs by route.
  * Opt-in route: open, at base and at tip. The unread C++ unit
    `src/simdutf/flb_simdutf_connector.cpp` names `cmt` (43 refusals).
  * System route: no row reaches it.
* **r105's 12 rows** are Unknown at base and at tip.
  * `cio_file_up` and `cio_file_up_force` are refused on
    `cio_options.log_cb`.
  * The `ic->chunk` rows (`flb_input_chunk_down` and
    `flb_input_chunk_set_up_down`, both routes) read `indirect memory access`.
  * `flb_storage_chunk_restore_state` (system route) reads
    `unmodeled call … in branch condition`.
  * Both of those are W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS.

**Can the existing clause state `flb_log_print`'s reach? No.**

* `resource_callback_member_invoked(OBJ, TAG.FIELD, A…)` needs a depth-one
  pointer parameter as `OBJ` (`contract_callback.rs`), or the supplied
  object. `flb_log_print`'s `cmt` comes from a global
  (`config->log->metrics`). `file` is a borrowed pointer parameter, but
  naming it as the object would be a false statement.
* The loader refuses a variadic tail beside any callback clause
  (`contract_loader.rs`, "a retention clause stands only beside plain
  parameter and result predicates"; VARIADIC-TAIL-BESIDE-CALLBACK-CLAUSES).
  `flb_log_print` declares `resource_variadic_borrowed_tail()`.
* Dropping that tail clause to make room would refuse every `flb_*` call
  that passes an argument.

So the declaration is unchanged, and `providers/` is unchanged. Even if the
reach were stated, it would not be decided on the opt-in route, because
`cmt.log_cb`'s run set is open. The three `flb_log_print` candidates stay
refused.

## 2. The rule: a candidate names its definition (12n, amended)

New module `crates/qcore-c-gateway/src/member_definition_identity.rs`, with
hooks in three existing files:

* **A designator whose name no other unit gives a static function** stays
  the plain name. Nothing changes for any other member.
* **Otherwise it is qualified by its definition** (C11 6.2.2), which
  replaces r116's opening of the member:
  * the storing unit's own static, `name@ID`. `ID` is
    `MemberFacts::unit`, the SHA-256 of the preprocessed text `read_unit`
    read;
  * or the external function, `name@external`, when the storing unit
    defines no static of that name.
* **A storing unit with no identity keeps the member open.** This covers the
  declarations' unit and facts recorded before this card. An unresolved
  definition never closes the member.
* **How a deciding unit reads a qualified candidate** (`resolve_here`):
  * its own static becomes the plain name. The unit's identity is the
    SHA-256 of its analysed text (`IndirectCallUnit::source_sha256`), and it
    must define the name as static. The in-unit summary or a name-keyed
    contract then applies, exactly as for a direct call there;
  * an external candidate becomes the plain name where the unit defines no
    static of that name;
  * any other candidate stays qualified. That spelling names no contract,
    so the call is refused with `callback-uncontracted`.
* **Two build variants with byte-identical text** share an identity, so they
  are one definition.

**Lean.** `proof/QCore/MemberDefinitionIdentity.lean`, audited by
`proof/AuditMemberDefinitionIdentity.lean`. It has 9 theorems. Their axioms
are none or `propext`.

* The opening and qualification cases: `an_unshared_name_stays_plain`,
  `an_unresolved_definition_opens`,
  `a_qualified_candidate_is_its_definition`.
* Reading by name: `read_by_name_only_where_it_denotes_it` and
  `decided_by_name_only_for_the_same_definition`. A candidate stored in one
  unit is read by name in another only where the name denotes the same
  definition in both.
* Never read by name: `another_units_static_is_never_read_by_name`,
  `a_shadowed_external_is_never_read_by_name`.
* Rust parity: `vectors_hold` and `resolve_vectors_hold`, against the Rust
  `IDENTITY_VECTORS` and `RESOLVE_VECTORS`.

**Tests**, in existing targets:

* Unit tests in `member_definition_identity`: both vector tables, two units'
  own statics, an external designator beside another unit's static, and a
  unit without identity.
* `tests/log_print_member_contracts.rs`, re-pinned deliberately: r116's
  `a_static_candidate_name_of_several_units_opens_the_member` is now
  `…_closes_by_definition`. Even a contract keyed by the name `log_cb` leaves
  the call `callback-uncontracted`.
* New: `the_own_static_definition_decides_and_another_units_does_not`. The
  facts are read from the text as the pre-pass preprocesses it.
  * The unit's own `log_cb` summary decides the call Safe when another unit
    only defines a `log_cb`.
  * The call is refused once that unit also stores its own `log_cb`.
  * This is the control that the pre-pass identity and the analysed identity
    agree.

## 3. Measurement

Each side was built from its own `git archive` tree with its own release
binary ([scripts/run.sh](scripts/run.sh), copied from r116 with paths
changed). Base `e1b96cd04`, tip `83a5b3af0`. Totals and digests are in
[measurement.json](measurement.json). Changed rows are in [rows/](rows/), from
[scripts/changed.py](scripts/changed.py).

`quirin-audit measure --declared` cannot run on this host: there are no
pinned inputs. It was not run, and nothing is fabricated.

| Route | Base | Tip | Status moves |
|---|---|---|---|
| system | 120 / 0 / 324 / 4 | 120 / 0 / 324 / 4 | none |
| opt-in current | 1,217 / 2 / 3,578 / 7 | 1,217 / 2 / 3,578 / 7 | none |

This is as predicted. No row moves `Unknown -> Safe`.

The only changed rows are Unknown rows whose `cio_options.log_cb` refusal
changes leaf:

* system: 4 rows, `cb_queue_chunks`, `sb_segregate_chunks` and
  `flb_input_chunk_create` ×2;
* opt-in: 15 rows, the ten ChunkIO home rows, `cio_file_content_copy`,
  `cio_file_up`, `cio_file_up_force` and `flb_input_chunk_create` ×2.

On each of these rows, the base reading `callback-member-open (a formal that
is not a function pointer)` becomes ``callback `log_cb@6fd2632c…` (from
`cio_options.log_cb`) has no contract in force (callback-uncontracted)``. These
are the same rows r116's merged-to-tip comparison changed.

r105's 12 rows do not come back:

* every deciding unit meets another unit's `log_cb`;
* `cmt.log_cb` is open on the opt-in route;
* eight of the 12 are also held by W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS.

## 4. Stop: contracts keyed by definition

A contract is keyed by function name. `quirin-audit pin` records every site
of that name (`c_identity::SourceSite`: path, declaration and body digests)
and keeps the contract in force only when all of them match. Declaring one
`log_cb` (for example `tools/cio.c`'s `printf`-only body) therefore needs a
new identity: a contract and lock entry tied to one definition. Fail-closed
reasoning does not settle three questions:

* how a declaration names its definition;
* how the lock pins only that path's sites;
* how a run matches a unit to that path. Compile-database paths versus
  source-root paths are involved, and constraint 11 forbids normalising the
  spelled path.

The options:

1. **A per-definition contract.** A declaration qualifier names the
   definition's source-root path. The lock pins only that path's sites. The
   pre-pass records each unit's path relative to the checkout, and the
   gateway reads `name@ID` through the matching path.
   * Cost: contract-language, schema, pin and gateway changes, plus a ruling
     on path identity.
2. **Cross-unit summaries for static candidates (recommended).** A static
   candidate's W4 summary would be computed in its defining unit and carried
   by `(name, unit identity)`. It would be replayed as rule 4c replays an
   external home, and the identity this card adds is the key.
   * No trusted declaration is involved: it is derived from bodies.
   * Cost: extending rule 4c's census, replay and certificate identity to
     internal linkage.
3. **Review every same-name body under one name-keyed contract.** This is
   possible only when one statement holds for all 12 bodies. It does not
   here, because three of them reach `flb_log_print`.

Whichever option is chosen, the rows come back only when every candidate is
decided. That also needs `flb_log_print`'s reach stated with a new
member-invocation object form (a non-parameter object), and
VARIADIC-TAIL-BESIDE-CALLBACK-CLAUSES. It also needs `cmt.log_cb` closed on
the opt-in route, which today is held open by the unread `simdutf` C++ unit.
Eight of the 12 rows also need
W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base e1b96cd04
--out private/gate` ran at `83a5b3af0` plus an uncommitted
`docs/reports/member-closure-definition-identity/` that had no README yet.
It exited 1, from one Python test:

| Step | Result |
|---|---|
| submodules, fmt, Clippy, both probes | 0 |
| Rust suite | 0: 731 units, 10,614 passed, 0 failed, 24 ignored |
| Lean (`check_lean_audits.py`) | 0: 557 audits |
| Python suite | 1: 834 tests, 1 failed |
| provider gate | not selected (`providers/` unchanged) |

The failure was this card's own:
`test_report_hygiene…test_real_repository_passes_hygiene_and_index_checks`.
The new report directory was not yet in the generated report index.
`build_docs_index.py` was rerun with this report. The Python suite was then
rerun on the records commit `ddf22ab97` as the gate runs it
(`QUIRIN_CARD_GATE_BASE=e1b96cd04`): exit 0, 834 tests
(`private/logs/python3.log`). A rerun without that variable fails only
`test_the_derived_facts_are_recomputed_rather_than_carried`. The matrix's
`lean_audits` (555) lags the tree (557), and the integrator regenerates it at
landing. Also run:

* `log_print_member_contracts`: 10 passed;
* the gateway `member` unit tests: 160 passed;
* the LLP64 scan: 0 counted, exit 0;
* `check_report_hygiene.py`: 0;
* `apply_amendments.py --check --profiles-base e1b96cd04`: 0.

Logs are in `private/gate/` and `private/logs/`.

## Increment paragraph

In [integration-amendments.json](integration-amendments.json)
(`increment_paragraph`).

## Follow-ups

* **MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL is amended.** The identity half
  is discharged. What remains is a contract or summary keyed by definition
  (section 4), plus `flb_log_print`'s reach.
* **W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT is amended.** The existing
  clause cannot state `flb_log_print`'s reach, and `cmt.log_cb` is open on
  the opt-in route (simdutf C++ unit).
* **W46-FLUENT-METADATA-CALLBACK-EFFECT is amended.** The refusal reason is
  now `callback-uncontracted` (qualified `log_cb`).
* **Not changed here:** `MemberFacts::internal` records a definition as
  static only when the definition itself spells `static`. A definition
  without the keyword, made internal by an earlier `static` prototype
  (6.2.2p4–5), is read as external. That under-reads statics, so a
  designator of such a function is read as the external one. This is true
  before this card too, for plain names. The repair would narrow rule 12n's
  formal scoping, so a card that measures it should make it.
