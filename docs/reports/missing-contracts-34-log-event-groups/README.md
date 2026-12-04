# MISSING-CONTRACTS-34-LOG-EVENT-GROUPS

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r127, rows #32-#36). Queue row **#34** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `27f1d9c55`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code and no rule
change; no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-34-LOG-EVENT-GROUPS** (USER DECISION 2026-12-04; queue row
#34; [report](README.md)). New provider module
`quirin-provider-fluent-bit:fluent_bit/log_event_groups.qv` declares nine of
the eleven row-34 candidates in resource contract v1, each body read at
`1a9b0d532` (all defined directly in `src/`):
`flb_log_event_encoder_get_error_description` and
`flb_log_event_decoder_get_error_description` return a string literal from a
fixed `switch` (no custody, `resource_return_none()`, as `gai_strerror` and
`flb_plugin_alias_get` already state); `flb_log_event_encoder_reset_record`,
`flb_log_event_encoder_group_init`, `flb_log_event_encoder_group_header_end`
and `flb_log_event_encoder_group_end` borrow `context` (they compose the
already declared `begin_record`, `set_timestamp` and `commit_record`, and
free only scope nodes `context` owns); `flb_log_event_encoder_dynamic_field_flush`
borrows `field`; `flb_log_event_decoder_decode_timestamp` borrows `input` (a
`msgpack_object *`, not a by-value struct) and `output`;
`flb_log_event_encoder_append_string` copies `value` into `context`'s sbuffer
and borrows every argument. Omitted fail-closed:
`flb_log_event_decoder_create` (owned result whose only release,
`flb_log_event_decoder_destroy`, frees under `dynamically_allocated` and is
undeclared; it also stores `input_buffer` in the decoder) and
`flb_log_event_encoder_dynamic_field_scope_leave` (frees a scope node owned by
`field->scopes`, only when non-NULL: container custody). Call sites
re-measured at `1a9b0d532` (14/3, 7/7, 7/2, 7/3, 6/3, 5/3, 5/5, 5/5, 5/5, 5/1,
5/3; none a macro or static inline; none already declared). Pinned with 0
flexible (338 pinned, 9 added, no existing entry changed); `contracts.py
sync`/`check` exit 0. No system unit calls any candidate, so the prediction
is that no system row moves; no route was run by the card (the integrator
measures the batch once).

## Declarations

| Function | Source dir | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|---|
| `flb_log_event_encoder_get_error_description` | `src/` | `src/flb_log_event_encoder.c:447-485` | `error_code` borrowed | none (string literal) |
| `flb_log_event_decoder_get_error_description` | `src/` | `src/flb_log_event_decoder.c:522-583` | `error_code` borrowed | none (string literal) |
| `flb_log_event_encoder_reset_record` | `src/` | `src/flb_log_event_encoder.c:321-330`; `src/flb_log_event_encoder_dynamic_field.c:235-246` | `context` borrowed | none |
| `flb_log_event_encoder_dynamic_field_flush` | `src/` | `src/flb_log_event_encoder_dynamic_field.c:220-233`, `:197-218`, `:79-112` | `field` borrowed | none |
| `flb_log_event_decoder_decode_timestamp` | `src/` | `src/flb_log_event_decoder.c:180-243`; `src/flb_time.c:277-311` | `input`, `output` borrowed | none |
| `flb_log_event_encoder_group_init` | `src/` | `src/flb_log_event_encoder.c:488-505`, `:337-345`, `:367-385` | `context` borrowed | none |
| `flb_log_event_encoder_group_header_end` | `src/` | `src/flb_log_event_encoder.c:507-517`, `:347-365` | `context` borrowed | none |
| `flb_log_event_encoder_group_end` | `src/` | `src/flb_log_event_encoder.c:519-541` | `context` borrowed | none |
| `flb_log_event_encoder_append_string` | `src/` | `src/flb_log_event_encoder_primitives.c:386-406`, `:209-230`, `:35-160` | `context`, `target_field`, `value`, `length` borrowed | none |

The module header cites each custody fact and lists what is NOT CLAIMED:
nullability of `context`, `field`, `input`, `output` (each dereferenced
unguarded), survival of pointers into the encoder's or a field's sbuffer
across these calls (cleared or reallocated), and the static lifetime of the
error strings (stated only as custody-free).

Placement: all eleven candidates are defined directly in `src/`
(`flb_log_event_encoder.c`, `flb_log_event_decoder.c`,
`flb_log_event_encoder_dynamic_field.c`, `flb_log_event_encoder_primitives.c`),
so under the batch's directory-mirroring rule the module stays at
`fluent_bit/log_event_groups.qv`; no nested module is needed.

## Omissions

- **`flb_log_event_decoder_create`** (`src/flb_log_event_decoder.c:122-149`).
  It returns a fresh `flb_calloc` decoder (freed through
  `flb_log_event_decoder_destroy` on its init-failure path) with
  `dynamically_allocated = FLB_TRUE`. Its only release,
  `flb_log_event_decoder_destroy` (`:151-178`), frees the context only when
  `context->dynamically_allocated` is set, and row 2 omitted it fail-closed for
  that reason; no provider declares it (`grep` over `providers/*/contracts`).
  An owned result with no declared release is refused by the batch rule (r126
  withdrew `flb_downstream_create` for the same reason). Independently, the
  init stores `input_buffer` in `context->buffer`
  (`flb_log_event_decoder_reset`, `:75`), a retention the declaration would
  also have to state. Confirmed an omission.
- **`flb_log_event_encoder_dynamic_field_scope_leave`**
  (`src/flb_log_event_encoder_dynamic_field.c:79-112`). It returns early
  without freeing when `scope` is NULL; otherwise it unlinks `scope` from
  `field->scopes` and frees it. The node is owned by `field`'s list (allocated
  by `..._scope_enter`, `:37-77`) and reaches callers only through
  `..._scope_current` (`:23-35`), a pointer into `field`: the caller never holds
  custody of it, and a `resource_released(scope)` would claim a release of a
  resource the caller does not own. Container custody, conditional on
  non-NULL: omitted. All five call sites are in its own unit.

Not omitted, though the brief flagged them: `decode_timestamp` takes
`msgpack_object *input` (a pointer; prototype
`include/fluent-bit/flb_log_event_decoder.h:84`), not a by-value struct; and
`flb_log_event_encoder_append_string` is a real function
(`src/flb_log_event_encoder_primitives.c:386`; the `..._body_macros.h`,
`..._metadata_macros.h` and `..._root_macros.h` macros expand to it, they do
not replace it).

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses; definitions excluded):
`encoder_get_error_description` 14/3 (15/4), `decoder_create` 7/7 (8/8),
`encoder_reset_record` 7/2 (8/2), `encoder_dynamic_field_flush` 7/3 (8/4),
`decoder_decode_timestamp` 6/3 (7/3), `decoder_get_error_description` 5/3
(6/4), `encoder_group_init` 5/5 (6/6), `encoder_group_header_end` 5/5 (6/6),
`encoder_group_end` 5/5 (6/6), `encoder_dynamic_field_scope_leave` 5/1 (6/1),
`encoder_append_string` 5/3 (6/3). No candidate is a macro or a static inline
and none was already declared under `providers/*/contracts`. Calling units:
the four log-event units, `src/flb_mp.c`, `src/flb_processor.c`,
`src/flb_router_condition.c`, `src/opentelemetry/` (three units) and eleven
plugin units. [scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt): 0 references in each
of the eight fluent-bit-system units.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`b648ab6ba`) before the semantic commit.

Not measured by the card, as the batch's common section directs: the
fluent-bit-system route stalls on this host over these inputs (r126), opt-in
current is the integrator's batch measurement, and pinned routes (`quirin-audit
measure --declared`) cannot run on this host. No moved row and no
Unknown -> Safe move is claimed. Where a move could appear: only in units
calling the nine; a caller row blocked only by one of these calls can move
Unknown -> Safe. None of the nine returns custody, so none can expose a leak.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: 338 pinned, 0 flexible, the nine new entries
  added, no existing entry changed (the lock diff is insertions only).
- `python3 providers/contracts.py sync` then `check`: exit 0 (the first sync,
  before the pin, exits 1 asking for the pin, as designed).
- No host path in `providers/`.
- Not written by pin or sync, added by hand in `4c0d5592f`: the module's
  `include_str!` entry in `providers/quirin-provider-fluent-bit/src/lib.rs`
  and its line in `cycle19-resource-contracts.json`. Without them the first
  scoped gate failed seven tests (`contract_loader` 3, `neighbours` 1,
  `prod_contracts` 1, `provider_selection` 2), each loading 117 modules
  against the locks' 118 (logs under `private/gate-attempt1/`).

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` (one
sorted insertion each, or generated: resolve by re-running pin and sync),
`docs/reports/INDEX.md` (regenerate) and the queue row #34 line of
`missing-contracts-queue.md`. No analyser crate is touched.

## Follow-ups

- `flb_log_event_decoder_create` and `flb_log_event_decoder_destroy` stay
  undeclared until the vocabulary can state a release conditional on a
  context flag (or a `create`-specific destroy is proven unconditional).
- Precedent noted, not changed: `flb_log_event_encoder_create` is declared
  `resource_return_owned(nullable)` in `fluent_bit/mp_pack_aws_sqldb.qv` (row
  10) although its release, `flb_log_event_encoder_destroy`, is undeclared for
  the same `dynamically_allocated` reason. That is the shape r126 withdrew
  `flb_downstream_create` for; whether to withdraw it is the integrator's call.

## Gate

Every command through `private/toolchain/env.sh`, heavy steps under
`scripts/gate_slot.py`; logs under the worktree's `private/mc34/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 27f1d9c55` (attempt 1, tip `c8000aeae`) | not completed | rust suite 3529 passed, 7 failed (the 117/118 module-count mismatch above); stopped by the card after the rust suite, logs `private/gate-attempt1/` |
| `scripts/gate_scope.py --base 27f1d9c55` (tip `4c0d5592f`) | 0 | 17 steps passed: fmt, Clippy (5 scopes), rust suite 279 units, 3536 passed, 0 failed, 10 ignored; reevaluation probe and follow-up; Python suite 861 tests; provider package build and verify (5 packages); provider workspace test 190 passed, 0 failed, 1 ignored; provider fmt and Clippy. Lean: none in scope. `private/gate/gate.json` |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed (lib) + 0 (doc-tests) |
| `providers/contracts.py check` | 0 | |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

No test fixture was added or changed (no Windows-types scan needed), no Rust
code changed beyond the provider's `include_str!` list (no Windows-target
Clippy), and no route was run.
