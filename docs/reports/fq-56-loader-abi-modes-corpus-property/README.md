# FQ-56: LOADER-ABI-MODES-CORPUS-PROPERTY

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `24d4db098`, branch `card/fq-56-loader-abi-modes-corpus-property`.
Follow-up `LOADER-ABI-MODES-CORPUS-PROPERTY` (source
[stability-reeval-2](../archive/language-and-tooling/stability-reeval-2/README.md);
triage FT-1 Batch M, effort S, area gateway, no `depends_on`).

**Narrowed 2026-12-16** (user decision "Land 4, narrow FQ-56"): at integration
the first version moved two pinned `Safe` callers (of `flb_output_name` in
`retry_lifetime`, of `flb_input_name` in the `slot_move_interior_borrow`
lock) to `Unknown`. §3a states the narrowing, §6 replaces the first
version's "no movement" claim with a measurement that covers the units it
missed, and §§4, 5, 7 and 10 are updated. The first version's text is kept
where it still holds.

## Increment paragraph

**FQ-56 LOADER-ABI-MODES-CORPUS-PROPERTY** (2026-12-15, narrowed 2026-12-16; base `24d4db098`). Constraint 8's mode gate admitted every refinement inside one custody duty, sound only because every derivable comparison in the pinned corpus measured a nullability refinement. A re-run census (433 of 981 unit/environment pairs) found that premise broken: `cio_chunk_unlock`, `cio_file_native_resize`, `flb_oauth2_invalidate_token` declare `resource_borrowed` where W4 derives `Owned{nonnull}`, and `yyjson_doc_get_root`, `ctr_id_get_buf`, `ctr_resource_span_get_resource` declare a `Derived` result where W4's ordinary summary has none. The gate now decides the property: `mode_withdrawal` withdraws with `mode-refinement-contradiction` on any mode difference surviving nullability erasure. The first version also withdrew the faithful `flb_input_name`/`flb_output_name` declarations and moved two pinned `Safe` callers to `Unknown`; narrowed by user decision, a declared `Derived` result over an ordinary `None` is now compared against the validated W43/rule 119 derived-result route's result for the same body (`compared_summary`, never installed), which admits `flb_input_name`, `flb_output_name` and `ctr_resource_span_get_resource` and keeps `ctr_id_get_buf`, `yyjson_doc_get_root` and the three `Owned` rows withdrawn. Lean `QCore.DeclaredModeAgreement` gains `decision`, `compared` and 36 audited theorems, among them `an_admitted_pair_differs_in_nullability_only`, `an_admitted_derived_declaration_matches_its_alternative` and `the_narrowed_gate_still_refuses_every_duty_contradiction`, bound to Rust by two checksums. Both pinned tests pass unchanged; `quirin-audit current` at Fluent Bit `26af7778b95` over 14 units (493 functions) moves no row from base. `LOADER-ABI-MODES-REFINEMENT-ORDERING` is narrowed to the five remaining withdrawals. ([report](../../reports/fq-56-loader-abi-modes-corpus-property/README.md))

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

## 3a. The narrowing: a declared `Derived` result over an ordinary `None`

**Why the first version was wrong for this shape.** W4's ordinary routes
publish a `None` result for a body that returns a member read of a borrowed
formal (`if (ins->alias) return ins->alias; return ins->name;`): the read
carries no custody. Rule 36 refines that neutral result with the W43 / rule
119 derived-result route (`infer_derived_result`, `derived_member_return`),
but card R135-3 (`302745e28`) guards the refinement with
`environment.contract(function).is_none()`, so a declared `None` contract is
never overridden. For a *declared* parent-borrowed accessor the ordinary
summary's `None` therefore measures that guard, not the body, and the first
version's refinement arm withdrew `flb_input_name` and `flb_output_name`,
whose declarations are faithful (`resource_return_borrowed_from(ins,
nullable)`; rule 13a already validates them structurally in the defining
unit).

**Route taken: (a), a W4 derivation, consulted by the gate only.** The task
offered (a) teaching W4 to derive `Derived` for a load through a parameter, or
(b) an ordering that admits a `Derived` declaration over a `None` derivation.
W4 already derives it (rule 119); what was missing is the gate reading it. The
gate now compares a declared `Derived` result over an ordinary `None` result
against the validated derived-result route's result for the same body:

- `legacy_summary::derived_result_refinement` is rule 36's refinement without
  R135-3's declared-function guard: the body must be an exact-formal or rule
  119 derived-member return candidate, the W43 route must publish a validated
  `Derived` result (every non-NULL exit traces to one borrowed formal; a
  tracked local allocation, a multi-formal join, a released, consumed or
  returned base refuse it; it never publishes `Owned`), and its parameter
  vector must equal the ordinary summary's exactly.
- `legacy_declared_modes::compared_summary(declared, derived, alternative)`
  replaces the ordinary `None` result by the route's result only when the
  declaration's result is `Derived` and the route's result is `Derived`;
  every other pair, and every other alternative, is left unchanged.
  `mode_withdrawal` then decides as before. `refined_summary` consults the
  route only on that arm, never for a self-dependent record (U7: a recursive
  component a declaration governs, whose record may have read the declaration
  back), under `contract_dependencies::unrecorded` (no consultation is added
  to any row).
- Nothing is installed or applied: the R135-3 guard in
  `infer_validated_summary` is unchanged, so the defining function keeps its
  `SummaryConflict`, `CustodyDerivation::records` publishes nothing new, and a
  declared `None` is still never overridden.

**Why (b) was not taken.** An ordering "a `Derived` declaration is no weaker
than a `None` derivation" is not sound on its own: W4's `None` is also what a
body that returns a pointer to another object, or a NULL-only body, derives,
and a declaration claiming the result borrows from `ins` then tells callers
something no derivation established. Admitting over the bare `None` would rest
the caller's verdict on an unvalidated claim. Route (a) admits only where a
validated derivation of the body states the declared relation.

**What `None` means here, and why admitting cannot hide a defect.** An
ordinary `None` result means the validated ordinary summary hands the caller
no custody at the result on any exit. The narrowed gate admits a `Derived`
declaration over it only when, in addition, the W43 route validates that
every non-NULL exit returns a pointer derived from the declared formal with
the declared extent and `const` mark. So:

- *Leak*: a body returning a fresh allocation derives `Owned` (a duty
  contradiction, refused before this arm; `the_narrowed_gate_still_refuses_every_duty_contradiction`),
  and the route never publishes `Owned` (`a_non_derived_alternative_changes_nothing`).
- *Double free*: the admitted result is `Derived`, which callers may not
  release (rule 119's `caller_free_of_derived_member_refused`); a body that
  releases or consumes the formal derives a different parameter mode, and a
  parameter difference is never repaired (`a_parameter_refinement_still_withdraws`).
- *Use after free*: the admitted result is borrowed from the declared formal,
  so its lifetime ends with that formal exactly as the declaration says; a
  result from another formal or another extent stays withdrawn
  (`an_admitted_derived_declaration_matches_its_alternative`).

Relative to the base gate (duty relation only), the narrowed gate refuses a
superset (`the_narrowed_gate_still_refuses_every_duty_contradiction`);
relative to the card's first version it differs on the `Derived`-over-`None`
arm only (`the_narrowed_gate_moves_only_the_derived_over_absent_arm`). A
caller can therefore never be more `Safe` than on main.

**The census rows of this shape, re-examined** (reproductions of the bodies at
Fluent Bit `26af7778b` under their production declarations, test
`the_derived_census_rows_under_the_narrowed_comparison`):

| name | body | declared | route result | decision |
|---|---|---|---|---|
| `ctr_resource_span_get_resource` | `return resource_span->resource;` | `Derived{0, Borrowed, nullable}` | `Derived{0, Borrowed, nullable}` | **admitted** |
| `ctr_id_get_buf` | `return cid->buf;` (`void *` function, `cfl_sds_t` member) | `Derived{0, Borrowed, nullable}` | none: the implicit `char *` to `void *` conversion is not one of rule 119's Clang-confirmed shapes | **withdrawn** |
| `yyjson_doc_get_root` | `return doc ? doc->root : NULL;` | `Derived{0, Interior, nullable, const_dropped}` | not that `Interior`, `const_dropped` reading | **withdrawn** |

The two withdrawals cost precision, not soundness, and stay under
`LOADER-ABI-MODES-REFINEMENT-ORDERING` (§7).

**Measurement caveat.** `declared_mode_census` reads raw tokens without the
Clang AST that rule 119 confirms its shapes against, so the census reports
`Contradicted` for every row of this shape, admitted or not; the analysis
entry points with a Clang AST (`analyze_unrestricted_c11`, the `quirin-audit
current` route) decide as above. §2's census rows are unchanged as a
measurement of the comparison; the census example now prints the compared
(refined) summary where one was derived.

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

**The narrowing (§3a).** `Environment` gains `alternative : Name → Option
ResultMode` (default `none`, so `QCore.MetricTraceContractGaps` builds
unchanged), `compared declared derived alternative` models
`compared_summary`, and `withdrawal` reads `decision declared (compared …)`.
`decision`, its checksum and every theorem above are unchanged;
`an_agreeing_summary_applies_the_declaration` and
`a_compared_contradiction_withdraws` now go through `compared_self` and
`decision_compared_of_contradiction`. Nineteen theorems added, all audited
(`propext` at most, no `sorry`, no project axiom):

| theorem | states |
|---|---|
| `compared_self` | a summary equal to the declaration is compared as it is, whatever the alternative |
| `compared_parameters`, `resultDuty_compared`, `contradiction_compared` | the compared summary keeps the parameters and the result duty, so the duty relation reads it exactly as the ordinary summary |
| `decision_compared_of_contradiction` | a duty contradiction of the ordinary summary refuses the compared one with the same key |
| `compared_without_an_alternative` | no route result, no change: the first version's decision |
| `compared_changes_only_a_derived_declaration_over_an_absent_result` | the alternative is read only for a declared `derived` result, an ordinary `absent` result and a `derived` alternative |
| `a_non_derived_alternative_changes_nothing` | an `owned`, `reallocated`, `removed` or `absent` alternative is never compared against |
| **`the_narrowed_gate_still_refuses_every_duty_contradiction`** | the narrowed gate never admits what the base gate refused |
| `the_narrowed_gate_moves_only_the_derived_over_absent_arm` | it differs from the first version on that arm only |
| `a_parameter_refinement_still_withdraws` | a non-nullability parameter difference is withdrawn whatever the alternative |
| **`an_admitted_derived_declaration_matches_its_alternative`** | the fail-closed boundary: a `derived` declaration over an `absent` summary is admitted only with a route result equal to it up to nullability |
| `the_owned_census_rows_stay_withdrawn` | the `cio_chunk_unlock`/`flb_oauth2_invalidate_token` and `cio_file_native_resize` vectors withdraw for every alternative |
| `an_honest_field_load_accessor_is_admitted`, `an_honest_field_load_accessor_applies_its_declaration` | non-vacuity: `flb_input_name`'s vectors are admitted with the route's result and withdrawn without it, and its environment applies the declaration |
| `a_fresh_allocation_under_a_derived_declaration_is_withdrawn` | an `owned` ordinary result refuses with `resultCustody` for every alternative |
| `a_mismatched_alternative_stays_withdrawn` | another base formal, another extent and `const` mark, an `owned` alternative all withdraw |
| `the_compared_domain_is_the_size_it_claims`, `the_compared_checksum_is_pinned` | 9 × 9 × 10 (declared result, ordinary result, alternative) triples, coded by refusal key, reduce to `650708` |

**Binding.** `the_compared_domain_checksum_matches_the_lean_decision`
computes `650708` from `compared_summary` and `mode_withdrawal` over the same
triples in the same order, and checks beside it that the alternative changes
the summary only on the one arm and that every duty contradiction keeps its
key.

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

Added by the narrowing (Clang-path end-to-end fixtures, the `m_*` family;
base `24d4db098`, first version `9bedb416c`, this tip; measured with one
scratch probe built at each revision, `private/fq56b/probe-*.log`):

| control | base | first version | tip |
|---|---|---|---|
| `an_honest_field_load_accessor_keeps_its_derived_declaration` (`if (ins->alias) return ins->alias; return ins->name;`, and `return ins->name;`) | Safe | **Unknown** (`mode-refinement-contradiction`) | **Safe** |
| `a_fresh_allocation_under_a_derived_declaration_is_withdrawn` | Unsafe (withdrawn, `mode-result-contradiction`) | same | same |
| `a_derived_declaration_the_route_does_not_validate_stays_withdrawn` (`return 0;`; `o = ins + 1; return o->name;`) | Safe | Unknown (`mode-refinement-contradiction`) | Unknown (same) |
| `a_borrowed_declaration_over_an_owned_body_stays_withdrawn` (census vectors, and `m_touch(p) { m_use(p); }` under `resource_borrowed`) | Safe | Unknown (`mode-refinement-contradiction`) | Unknown (same) |
| `the_derived_census_rows_under_the_narrowed_comparison` | — | — | `ctr_resource_span_get_resource` admitted; `ctr_id_get_buf`, `yyjson_doc_get_root` withdrawn (§3a) |
| `the_compared_domain_checksum_matches_the_lean_decision` | — | — | `650708` |

The fresh-allocation caller's `Unsafe` is the provisional leak a withdrawn
result exposes in this synthetic projection (the same direction as the
pinned `chunk_lifecycle_copy_body_withdraws_declaration`), not an upstream
defect. A member read of a *different* formal than the declared base never
reaches the mode gate: rule 13a withdraws such a `Borrowed`-extent
declaration first and the body's own validated summary governs.

The two pinned tests that the first version broke pass unchanged from main:
`retry_lifetime::retry_lifecycle_contracts::the_task_helpers_and_the_name_accessor_hold_and_their_caller_resolves`
and the `slot_move_interior_borrow` verdict lock
(`chunk_lifecycle_pinned_body_keeps_declaration`, `Safe`); neither file is
edited by this card.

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

### 6a. Correction and re-measurement (narrowing, 2026-12-16)

The paragraph above is **withdrawn as a claim about Fluent Bit**. Its
reproduction used `analyze_legacy_c_translation_unit` (no Clang AST) over four
unit groups that did not include `flb_input.c`/`flb_output.c`, and the census
behind its prediction left 548 of 638 `lib-fluent_bit` pairs uncounted. The
loader_abi_modes suite was the only Rust suite run, so two pinned `Safe`
expectations elsewhere (`retry_lifetime`, the `slot_move_interior_borrow` lock)
moved to `Unknown` unseen until integration.

**Measured now.** The standard `quirin-audit current` route (Clang AST) over a
restricted selection at Fluent Bit `26af7778b95` (a prepared checkout,
`quirin-audit prepare`, read-only), profile `contract/profiles/fluent-bit`, one
audit slot, three binaries each with its own tree's checkers: base
`24d4db098`, the first version `9bedb416c`, this tip `a049abaf1`. Selection
([`artifacts/narrowed-selection.json`](artifacts/narrowed-selection.json)): the
defining units `src/flb_input.c` and `src/flb_output.c`; callers
`src/flb_input_chunk.c`, `src/flb_task.c`, `src/flb_engine_dispatch.c`,
`plugins/out_kafka/kafka.c`; the census-row units `src/flb_oauth2.c`,
`src/flb_json.c`, `src/flb_pack.c`, `lib/ctraces/src/ctr_id.c`,
`lib/ctraces/src/ctr_resource.c`, `lib/chunkio/src/cio_chunk.c`,
`lib/chunkio/src/cio_file_unix.c`. Rows:
[`artifacts/narrowed-measurement.txt`](artifacts/narrowed-measurement.txt).

| binary | units | functions | Safe | Pending | Unknown | Unsafe | rows with `mode-refinement-contradiction` |
|---|---|---|---|---|---|---|---|
| base `24d4db098` | 14 | 493 | 174 | 7 | 312 | 0 | 0 |
| first version `9bedb416c` | 14 | 493 | 174 | 7 | 312 | 0 | 0 |
| tip `a049abaf1` | 14 | 493 | 174 | 7 | 312 | 0 | 0 |

**Moved rows: none**, base to first version and base to tip, in verdict and
in diagnostics. `flb_input_name` and `flb_output_name` are themselves `Safe`
on all three. Every in-unit function of `flb_input.c` (15) and `flb_output.c`
(3) that calls them directly or through `flb_plg_*` is already `Unknown` at
base for other reasons, so this route could not show the withdrawal; that the
first version also carries no `mode-refinement-contradiction` row here means
the route's per-unit derivation did not compare these names (or the
withdrawal was masked), and the movement it did cause is the one the pinned
fixtures show (§5). The fixtures, not this route, are therefore the evidence
for the restored `Safe` expectations, and this measurement is evidence only
that the narrowing moves nothing on these 14 units. Callers in other units
are never rewritten by the in-unit gate (`REFUTATION-MODE-REFINEMENT`).

## 7. What stays open

- `REFUTATION-MODE-REFINEMENT` (registered): the cross-unit refutation table
  (C06.4) still files only a duty contradiction as a refutation, so a
  declaration withdrawn in its defining unit on a non-nullability refinement
  is still applied at call sites in *other* units. Fail-closed in the
  defining unit; the cross-unit half is the same open shape the refinement
  arm closed in-unit.
- `LOADER-ABI-MODES-REFINEMENT-ORDERING` (registered, narrowed): the
  `Derived`-declared / `None`-derived shape is now compared against the
  validated derived-result route (§3a), which admits
  `ctr_resource_span_get_resource`, `flb_input_name` and `flb_output_name`.
  What remains: the three `Borrowed`-declared / `Owned`-derived declarations
  (`cio_chunk_unlock`, `cio_file_native_resize`,
  `flb_oauth2_invalidate_token`), which want a contract review, and two
  `Derived` declarations the route does not reproduce: `ctr_id_get_buf` (an
  implicit `char *` to `void *` return conversion outside rule 119's shapes)
  and `yyjson_doc_get_root` (declared `Interior`, `const_dropped`; the route
  publishes neither). Both cost precision only.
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
The narrowing adds `crates/qcore-c-gateway/src/legacy_summary.rs` (one new
function beside `infer_derived_result`, one accessor) and one re-export line in
`crates/qcore-c-gateway/src/legacy_c.rs`, which main and `integrate/fq13`
both edit elsewhere. A trial `git apply -3` of `24d4db098..a049abaf1` onto
`integrate/fq13` (`be1f5f79b`, FQ-55/57/58/59) applied cleanly; there
`gen_rule_docs.py --check` passes, `loader_abi_modes` 30, `retry_lifetime`
28 and `slot_move_interior_borrow` 43 tests pass, and `gateway_verdicts.py
check --base main` reports OK (48 locks, 338 top-level tests).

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

Narrowing (tip `a049abaf1` for code; logs in `private/fq56b/`):

| step | command | exit | notes |
|---|---|---|---|
| pinned binaries | `cargo test -p qcore-c-gateway --test retry_lifetime --test slot_move_interior_borrow --test loader_abi_modes` (build lane) | 0 | 28, 42, 30 passed; neither pinned file edited (`test4.log`, `test5.log`) |
| targeted Lean | `gate_lean.py --module QCore.DeclaredModeAgreement --module QCore.MetricTraceContractGaps --audit AuditDeclaredModeAgreement.lean` | 0 | 2 targets, 1 audit, `propext` at most (`lean2.log`) |
| Lean audits | `gate_slot.py lean -- check_lean_audits.py` | 0 | **668** passed (`lean-audits.log`) |
| fmt, clippy Linux, clippy Windows target | as above | 0, 0, 0 | `clippy.log`, `clippy-win.log` |
| scoped gate | `gate_scope.py --base 24d4db098 --out private/fq56b/gate` on `b7ce5e142` | 1 | submodules 0; fmt 0; Lean 0 (2 audits); clippy 0; **rust-suite 0** (777 units, 11,264 passed, 0 failed, 25 ignored, 1,505 s); probes 0, 0; Python 1: one failure, `test_gate_slot_lane.Rule.test_a_short_job_overtakes_queued_audits_and_a_draining_suite` (`short/1` != `short/0`, it read the host's live short lane while another job held it) |
| Python rerun | `python3 -m unittest discover -s scripts/tests` | 0 | 933 OK; the failing module alone 37 OK (`python-rerun.log`) |
| verdict locks | `gateway_verdicts.py check --base 24d4db098` | 0 | OK (25 locks, 322 tests); `--base main` on the branch reports 20 errors, all in suites main edited after the branch base (`descriptor_cell_protocols`, `libc_gap_declarations`, `retention_null_constant`), none touched here; on the trial merge onto `integrate/fq13`, `--base main` is OK |
| decision vectors | `gen_decision_vectors.py --check` | 0 | 31 files |
| LLP64 scan | `git diff --name-only 24d4db098 -- '*tests*' \| llp64_fixture_scan.py --stdin` | 0 | 0 counted (fixtures use the existing `AMBIENT_C` arms and no `size_t`) |
| production measurement | `quirin-audit current` ×3, one audit slot (§6a) | 0, 0, 0 | no moved row |
