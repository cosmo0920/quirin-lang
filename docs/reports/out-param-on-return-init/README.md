# OUT-PARAM-ON-RETURN-INIT: return-correlated writes

Card OUT-PARAM-ON-RETURN-INIT (USER DECISION 2026-12-15: "Yup, we inject both
two census and implementation cards to the current cycle. launch them.").
Base `7fce426f2`. Gateway rule **123**, contract specification **§C04.13.3**,
Lean module `QCore.ReturnCorrelatedWrite`. Siblings, not merged here:
UNINIT-ARG-CENSUS (ranking) and OUT-PARAM-UNCONDITIONAL-WRITERS
(writers that write regardless of the return).

## Increment

**OUT-PARAM-ON-RETURN-INIT (gateway rule 123, §C04.13.3).** The source
review's must-initialize walk treated `&x` as writing `x` only at a
non-relational `resource_out` position. Most real writers store a plain value
only on success and the caller tests the return, so `int r =
cmt_mpack_consume_uint_tag(reader, &timestamp); if (r == 0) use(timestamp);`
kept `UninitializedCallArgument` (`Unknown`). The contract language had no way
to say so: C04.13's `resource_out` creates custody, and `resource_borrowed`
says nothing about the pointee. The new clause
`resource_on_return(OP, K, resource_written(p))` states the write alone. It is
loaded total-or-reject beside a plain, relational or retaining declaration,
into a side table, and changes no custody entry. Rule 123 removes `x` from the
missing set only on a branch edge whose relation implies `OP K`, when the
declaration stands, the actual is exactly `&x`, and the result is tested
directly or through a protected automatic witness that no loop rewrites.
Declared for `cmt_mpack_consume_{uint,int,double}_tag` and
`cio_chunk_get_content`, and, with a C04.13 custody disposition for its two
heap slots, `cmt_exp_histogram_to_explicit`. Measured over 8 Fluent Bit
`26af7778b` units: source-review observations 95 → 60, 16 function rows
`Unknown` → `Safe` on the source-review row, no observation added, no custody
verdict moved. New suite `tests/out_param_on_return_init.rs` (23-case lock: 9 admitted, 14
controls); 14 theorems plus 2 generated vector theorems.

## 1. Check before building

C04.13 already partitions a declaration by return code, and the walk already
read a C04.13 disposition's `resource_out` on the proving edge
(`on_edge` → `RelationalContract::select`). It could not serve here: a
`resource_out` slot is fresh custody the caller must release, and turning the
plain `cmt_mpack_*` declarations into dispositions would also make every call
site that does not test the return `relational-untested` for custody. The
smallest sound addition is one predicate, `resource_written(p)`, admitted only
inside `resource_on_return` and read by nobody but the source review.

## 2. What changed

| File | Change |
| --- | --- |
| `crates/qcore-schemas/src/relational_post.rs` | `WrittenOnReturn`; `ReturnRelation::implies` (`!meets(other.negated())`, exact). |
| `crates/qcore-schemas/src/contract.rs` | `ResourceContracts::written_on_return` side table (serialized and hashed only when non-empty, in the restricted digest and `holds_name`), `standing_written_on_return(name, arity)` (function map, unwithdrawn relational or retaining entry of that arity), carried by `carry_side_declarations`, dropped by `withdraw_declaration`. |
| `crates/qcore-contract/src/contract_relational.rs`, `contract_loader.rs` | `written_clause`; validation: a `ptr<mut, …>` parameter whose one mode is an unconditional, unkinded `resource_borrowed`, at most once, over a signed result with `resource_return_none()`; installed beside the plain, relational or retaining entry. |
| `crates/qcore-c-gateway/src/return_correlated_write.rs` | The pure decision (`discharges`, `missing_after`) and its vector binding. |
| `crates/qcore-c-gateway/src/index_extent/source_observations.rs` | `CallStatus` (callee, relational outputs as before, written facts at exact `&x` actuals); `protected_witnesses`; loop entry drops written facts of a witness the loop may write; `on_edge` applies rule 123. The C04.13 path is unchanged. |
| `docs/QCORE_CONTRACT_SPEC_r0_3.md`, `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` | §C04.13.3 and the grammar production. |
| `docs/agents/rules/123.md` | Rule 123 (gateway). |
| `proof/QCore/ReturnCorrelatedWrite.lean`, `proof/AuditReturnCorrelatedWrite.lean` | Model and audit; vectors `crates/qcore-c-gateway/tests/vectors/return_correlated_write.vectors.json`. |
| `crates/qcore-c-gateway/tests/out_param_on_return_init.rs`, `tests/locks/out_param_on_return_init.verdicts.lock`, `tests/fixtures/contracts/written_on_return.qv` | Locked suite. |
| `crates/qcore-contract/tests/written_on_return.rs` | Loader admission and eight rejections. |
| `tests/fixtures/adversarial_never_safe.json`, `adversarial_never_safe.rs`, `tests/support/rule_entry_points.rs` | Rule 123 enrolled (profile `clang_gap_written`, two cases). |
| Providers | §3. |

## 3. Contracts declared

Each body read at Fluent Bit `26af7778b95dcdd148e4abe7afdddc94a7a2dcd7`, cited
in its module.

| Declaration | Clause | Body evidence |
| --- | --- | --- |
| `cmt_mpack_consume_uint_tag` (`cmetrics/mpack_utils.qv`) | `eq 0` writes `output_buffer` | `cmt_mpack_utils.c:88-113`: the one `return CMT_MPACK_SUCCESS` (`0`) follows the store; every other return is a nonzero error before it. |
| `cmt_mpack_consume_double_tag` | same | `:23-48`. |
| `cmt_mpack_consume_int_tag` | same | `:50-86`, both success arms store. |
| `cio_chunk_get_content` (`chunkio/resource_content.qv`) | `eq 0` writes `buf` and `size` | `cio_chunk.c:343-371`: both arms store both slots before returning `0`; other returns are `CIO_ERROR` or the failed `cio_file_read_prepare` status. |
| `cmt_exp_histogram_to_explicit` (`cmetrics/resource_metrics.qv`, new) | `eq 0`: `resource_out` of `upper_bounds` and `bucket_counts` (`ne 0`: borrowed), written `upper_bounds_count` and `bucket_count` | `cmt_exp_histogram.c:216-346`: returns `-1` or `0`; `0` only after the four stores of two checked `calloc` blocks and their counts. |

Pins: `cio_chunk_get_content` re-pinned at `26af7778b`, `046accf6` and
`1a9b0d532` (one body identity; the voided identity covered the last two); the
three `cmt_mpack_*` readers and the new histogram declaration at `26af7778b`
and `1a9b0d532` (one identity each), through `providers/user-crates-load-path.json`.
`contract-inventory.lock`: `resource_content.qv` 91 → 93 clauses. The
histogram declaration is bound to `cmetrics-check` in `quirin-plugin.json`;
`quirin-provider-settings.json` regenerated by `contracts.py sync`.
`providers/resource-view-exclusions.json` does not exist on the base.

Not declared, measured reasons:

- **`flb_pipe_read_all`** writes `count` bytes through `void *buf`, possibly
  partially before a `-1`; it returns `-1` or `count`. The caller tests
  `ret != sizeof(struct flb_output_dispatch *)` after storing the `ssize_t`
  result in `int ret` (`flb_engine.c:1725-1731`). Three things are missing,
  none a written-clause matter: a whole-object check of a `void *` slot
  against a byte-count actual (`sizeof(T)` equal to `x`'s type), reading a
  status through a narrowing conversion, and a `sizeof` comparand. A plain
  `resource_written(buf)` would claim a whole-object write of a `void`
  pointee, so the clause refuses it fail-closed. Follow-up
  RETURN-CORRELATED-WRITE-BYTE-COUNT.
- **`getaddrinfo`** delivers a heap list released by `freeaddrinfo`; a
  borrowed slot with a written fact would hide that acquisition, so it needs
  the C04.13 `resource_out` reading with an `addrinfo` kind, which the closed
  kind set lacks (`libc/stream_path_helpers.qv`). Already tracked by
  W43-DESCRIPTOR-REFUSED-SHAPES (appended).

## 4. Theorems (`QCore.ReturnCorrelatedWrite`)

Built on `QCore.RelationalPost` (`Op`, `Rel`, `meets` with its sampling
completeness).

- `negRel_sat`, `implies_sound`, `implies_complete`: `implies e f` holds
  exactly when every value satisfying `e` satisfies `f`.
- `discharged_use_is_written`: on a discharging edge every return value that
  reaches it is in the written class, so `x` was written on every path
  reaching the use.
- `a_reaching_unwritten_value_keeps_missing` (fail-closed), with instances
  `failure_branch_keeps_missing`, `wrong_constant_keeps_missing`,
  `weaker_relation_keeps_missing`, `untested_result_keeps_missing` and
  `every_premise_is_needed` (withdrawn declaration, inexact actual,
  unprotected witness); `exists_outside`.
- `the_rule_only_removes`.
- `the_measured_shapes_discharge` (non-vacuity: `r == 0`, the false edge of
  `r != 0`, `== 8` against `!= -1`).
- `dischargesArgs_sound`; generated `discharges_vectors_hold` (15 rows) and
  `implies_vectors_hold` (108 rows), bound to Rust by
  `return_correlated_write::tests::decision_vectors_hold`.

Every theorem depends only on `propext`, `Classical.choice` and `Quot.sound`.

## 5. Measured verdict movement

`quirin-audit current` (release, tip binary) over 8 units of a prepared
`26af7778b` checkout (`quirin-audit prepare`, an independent clone): Fluent
Bit `src/flb_input_chunk.c`, `src/flb_chunk_trace.c`; cmetrics
`cmt_decode_msgpack.c` and the five encoders calling
`cmt_exp_histogram_to_explicit`. "Before" is the tip binary on the base
`providers/` and `contract/` trees with checker packages built from base
sources (`package.py checkers` of the base tree); with no written fact loaded
the rule changes nothing, so this reads as base. A first "before" with
tip-built checkers (`private/measure/before/`) reported 29 spurious `Unknown`
rows: the cmetrics checker embeds the module digests it was built from
(`#built_modules`), so a checker and its contracts must come from one tree.
It is discarded as evidence.

**Written clauses only** (commit `c2090f95d`, `private/measure/before2/` →
`private/measure/after/`): functions 259 `[Safe=61 Pending=37 Unknown=160
Unsafe=1]` both runs; **no custody verdict moves**. Source-review
observations 95 → 68 (−27), functions carrying one 32 → 18, none added.

| Row (source review) | Removed | Row | Custody |
| --- | --- | --- | --- |
| `cmt_decode_msgpack.c`: `unpack_metric_ts`, `unpack_metric_start_ts`, `unpack_metric_value`, `unpack_metric_value_int64`, `unpack_metric_value_uint64`, `unpack_metric_value_type`, `unpack_histogram_count`, `unpack_histogram_sum`, `unpack_exp_histogram_count`, `unpack_exp_histogram_sum`, `unpack_summary_count`, `unpack_summary_sum`, `unpack_summary_quantiles_set` (13) | 1 each | `Unknown` → `Safe` | `Pending` (QP016, uncertified plugin claim), unchanged |
| `flb_input_chunk.c::get_input_chunk_record_count` (`:485-495`) | 4 | `Unknown` → `Safe` | `Unknown`, unchanged |
| `flb_input_chunk.c::flb_input_chunk_map` (`:1400-1555`) | 10 (`buf_data`, `buf_size`) | stays `Unknown` (18 left: `offset`, `tag_buf`, `tag_len`, other writers) | `Unknown` |

So 13 functions now have the uncertified-plugin `Pending` as their only open
item. `flb_chunk_trace.c` keeps its four rows: both calls discard the result
of `cio_chunk_get_content` (`:618`, `:716`), the "return ignored" control in
the wild. No row reaches `Safe` on both custody and source review.

**Histogram declaration** (commit `8725b6411`, `private/measure/after/` →
`private/measure/afterB2/`): functions 259 `[Safe=61 Pending=37 Unknown=160
Unsafe=1]`; **no custody verdict moves**. Five callers lose the leaf `call to
uncontracted function cmt_exp_histogram_to_explicit`
(`cmt_encode_cloudwatch_emf.c::pack_histogram_metric`,
`cmt_encode_influx.c::append_metric_value`,
`cmt_encode_prometheus.c::format_metrics`,
`cmt_encode_prometheus_remote_write.c::pack_complex_metric_sample`,
`cmt_encode_splunk_hec.c::format_metric`) and stay `Unknown` on their other
leaves; `format_metrics` gains the refusal `loop re-acquisition: an earlier
generation that may be live is still held` (its conversion runs per map in a
loop), still `Unknown`. Source review 68 → 60: the eight `free(bucket_values)`
and `free(upper_bounds)` rows go, through C04.13's existing `resource_out`
reading on the `== 0` edge; `append_metric_value` and `format_metrics` rows
`Unknown` → `Safe`.

**Card total** (base → tip): observations 95 → 60 (−35), **16 source-review
rows `Unknown` → `Safe`**, 0 observations added, 0 custody verdict moves.
Against UNINIT-ARG-CENSUS (branch `card/uninit-arg-census` tip `1dc0278f3`,
`summary.writers`, not merged): the census's A-direct class (a writer whose
caller tests the return) is the upper bound, 269 sites from 79 writers. The
five declared writers hold 35 of them (`cio_chunk_get_content` 14,
`cmt_mpack_consume_uint_tag` 10, `cmt_exp_histogram_to_explicit` 8,
`cmt_mpack_consume_double_tag` 2, `cmt_mpack_consume_int_tag` 1), and the card
removes exactly 35 observations (10 + 4 + 10 + 8 + 2 + 1, every one of
them), so **35 of 269** A-direct sites move. `flb_pipe_read_all` (12) and
`getaddrinfo` (5) are the named remainders (§3); the other 74 writers are the
census's ranking.

Report digests (SHA-256 of `diag.json`): before
`39e7314b19fe0fabe2d0154cead6e14155038b8e83c567c48a40fb5a7686cb83`, written
clauses `35986350010aa470c5d7c4640c84546b27a038715dd35b60817e19d6f4035971`,
with the histogram declaration
`51666b65271722d8458027bd6b61b2dbd5c324238be112dcfde308dca1875a89`; selection
`a71cf4d7b8fdac559388f978bdbbd3d23983cb1b21892617a52c40a1a673e450`.

## 6. Controls and gates

The locked suite pins, per case, the source-review row (`Safe` with no
observation, else `Unknown` with every message). Admitted: `if (r == 0)`;
`0 == r && flag`; early return on `!= 0`; early `continue` in a loop; the call
tested directly; `!r`; the `else` branch; `== 8` against `!= -1`. Controls
(all `Unknown`): use before the test, use on the failing branch, result
ignored, wrong constant, `>= 0`, overwritten before the test, `|| flag`, cast
actual, address-taken witness, `volatile` witness, `static` witness, a loop
that rewrites the witness, a narrowed result (`signed char n = f()`), a
callee without the clause. The fixtures pass the LLP64 scan.

Scoped card gate on `86b8912eb` (`sh …/private/toolchain/env.sh python3
scripts/gate_scope.py --base 7fce426f2 --out …/private/gate`), exit 0
([gate.json](gate.json); logs `private/gate/`):

| Step | Exit | Counts |
| --- | ---: | --- |
| submodules, fmt, clippy | 0 / 0 / 0 | |
| rust-suite | 0 | 789 units, 11,349 passed, 0 failed, 25 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |
| lean (all; proof root changed) | 0 | 677 audits passed |
| python | 0 | 933 tests OK |
| provider package build / verify-all / verify | 0 / 0 / 0 | 5 packages verified |
| provider-test | 0 | 224 passed, 0 failed |
| provider fmt / clippy | 0 / 0 | |

Targeted checks before the gate: `cargo test -p qcore-c-gateway --test
out_param_on_return_init --test adversarial_never_safe` (6 + 5 passed),
`-p qcore-contract --test written_on_return` (5 passed), the unit tests of
`return_correlated_write` (3) and `source_observations` (3); `gate_lean.py`
on the new module (0, 16 theorems audited); Windows-target Clippy
(`cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway -p
qcore-contract -p qcore-schemas --lib --test out_param_on_return_init --test
written_on_return -- -D warnings`, 0); LLP64 scan (`0 counted, 0 found`);
`providers/contracts.py sync` / `check` (0 / 0); `package.py checkers` (0);
`apply_amendments.py --check` (0); `check_report_hygiene.py` (0).

## 7. Findings and follow-ups

- **SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (registered).** The pre-existing
  C04.13 path in the same walk reads a named status with none of rule 123's
  protections: it accepts a `static`, `volatile` or address-taken witness, and
  a status recorded before a loop survives into the body although a later
  statement of the body rewrites it (the walk reads a body once). Each can
  discharge a `resource_out` slot on an edge the C does not prove. Rule 123
  carries the protections; the C04.13 path was left unchanged here because
  narrowing it moves rows outside this card.
- **RETURN-CORRELATED-WRITE-BYTE-COUNT (registered):** `flb_pipe_read_all` (§3).
- **W43-DESCRIPTOR-REFUSED-SHAPES (appended):** `getaddrinfo` (§3).
- **Census finding UNINIT-ARG-RELATIONAL-CONTRACT-NOT-APPLIED**
  (`ctr_mpack_utils.c:424,438` on core-throttle). The walk does cover the
  shape: a `while` inside the guarded branch of a `for` body, with a C04.13
  `resource_out` callee, `cfl_sds_t`-style pointer typedef and an indirect
  handler call, discharges `key` (four probes, all `Safe`; the shape is now
  the locked case `admitted_relational_while_in_for_branch`). The census's
  route loads `ctraces/resource_mpack_core.qv` (core-library-providers
  `ctraces`). The unit itself defines `ctr_mpack_consume_string_tag`
  (`:245`) and `ctr_mpack_consume_string_or_nil_tag` (`:47`), so C04.13's
  body validation (rule 11r) can withdraw the disposition there, and a
  withdrawn disposition discharges nothing. That is the most likely cause; it
  is not established by this card (no audit of that unit was run).
- A comparison whose literal Clang widens (`ssize_t n; n == 8`) is not read
  by the shared literal reader; recorded under the byte-count follow-up.
- `cio_chunk_get_content`'s result is discarded twice in
  `flb_chunk_trace.c`. This is a source-review `Unknown`, not a validated
  defect.

## 8. Files likely to conflict

`crates/qcore-c-gateway/src/index_extent/source_observations.rs` (the sibling
OUT-PARAM-UNCONDITIONAL-WRITERS edits the same CallExpr arm; its unconditional
writes should reuse `resource_written` outside `resource_on_return`, which this
card rejects so the spelling stays free), `crates/qcore-contract/src/contract_loader.rs`,
`crates/qcore-schemas/src/contract.rs`, the cmetrics and chunkio contract
modules and their locks (rerun `contracts.py sync` and re-pin), and the
generated `docs/agents/gateway.md`, `docs/agents/README.md`,
`proof/QCore.lean` and `docs/reports/INDEX.md`.
