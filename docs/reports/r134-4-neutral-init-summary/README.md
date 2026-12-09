# R134-4: Summaries for neutral struct initialisers (gateway rule 116)

**R134-4-NEUTRAL-INIT-SUMMARY** (batch r134, gateway rule 116; base `7d7f585b2`,
measured tip `52a297e26`). Relaxes rule 10v's W4 summary gate
(`has_pointer_store` in `legacy_summary.rs`) for neutral struct initialisers
(`crates/qcore-c-gateway/src/neutral_init_summary.rs`, hooks in
`legacy_summary.rs`, `member_store_retention.rs`, `legacy_retained_by.rs`,
`legacy_c.rs`): a body whose every admitted pointer store writes a neutral
constant (`Null`, `StringLiteral`, or `Function`) into a direct member
`F->m[.n…]` of an unrebound, unshadowed formal (or a frame-local record), with
every formal `Borrowed` and a `None` result, publishes a `RetainingContract`
carrying only `overwritten_paths` (withheld from the ordinary function map).
At a call site (`legacy_retained_by.rs`), the summary applies only when every
overwritten formal receives `&local` of a single automatic, non-pointer,
non-array, non-volatile local aggregate (`one_automatic_object` and
`every_reference_is`), and on the flow `local` is untracked, carries no
tracked/unknown binding on any place rooted at `local`, holds no active
retention or callback registration, is not an in-place custody storage object,
and holds no descriptor cell; any other actual (tracked owner, formal pointer,
global, static local, or local carrying custody) stays refused fail-closed.
Lean `QCore.NeutralInitSummary` (`AuditNeutralInitSummary.lean`, 10 audited
theorems, decision vectors mechanically bound to
`neutral_init_summary::DECISION_VECTORS`) proves that applying a valid
neutral-init summary at an admitted untracked-aggregate call site preserves
the caller's custody state identically and refuses tracked owners, formal
pointers, and aggregates holding custody. On `src/flb_json.c` at `1a9b0d532`,
all four callers of `flb_json_yyjson_init_alc(&allocator)`
(`flb_json_tree_read`, `render_msgpack_document_yyjson`,
`render_mutable_document_yyjson`, `flb_json_prettify`) stop reporting
`call to uncontracted function flb_json_yyjson_init_alc` while remaining
`Unknown` due to independent `yyjson` custom-allocator and helper blockers;
reduced local-aggregate fixtures move `Unknown -> Safe`.

## Probe and prediction

- Base probe notes: [PROBE.md](PROBE.md) (committed at `85c4a884a`).
- Pre-change prediction: [PREDICTION.md](PREDICTION.md) (committed at `f204f1ed2`).

On base `7d7f585b2` against Fluent Bit `1a9b0d532` (`src/flb_json.c`),
`flb_json_yyjson_init_alc` (`:133-139`) was already `Safe` (admitted by CG11 /
rule 10v), while all four callers (`flb_json_tree_read` `:1891`,
`render_msgpack_document_yyjson` `:663`, `render_mutable_document_yyjson`
`:703`, `flb_json_prettify` `:1266`) reported
`call to uncontracted function \`flb_json_yyjson_init_alc\``.

## What changed and soundness argument

Rule 10v (`pointer_store.rs`) deliberately withholds every W4 summary from a
body with an admitted pointer store: *"a caller would read `Borrowed` for the
formal whose object the body overwrote"*. If a caller passed a tracked owner
`s` (whose member `s->p` owned heap memory) or a local aggregate whose member
held custody, reading `init(s)` as plain `Borrowed` would silently drop that
obligation.

Rule 116 addresses that hazard directly at three layers:

1. **Callee body (`neutral_init_summary.rs`, `legacy_summary.rs`).**
   - Every admitted `LegacyInstruction::PointerStore` in the CFG must write
     one of the three neutral constant classes — `"null"` (`ValueClass::Null`),
     `"string"` (`ValueClass::StringLiteral`), or `"function"`
     (`ValueClass::Function`) — which carry no custody identity. Non-constant
     neutral classes (`FunctionPointerName`, `SelfAddress`, `InteriorAddress`,
     `SameObjectDerived`) and all non-neutral classes are refused.
   - Every store targets either a frame-local record (`owner.is_none()`, not a
     formal) or a direct member path `F->m[.n…]` of a formal `F` (at least one
     formal member overwritten).
   - The validated W4 custody contract must give every formal `Borrowed` and a
     `None` result (no release, no retention, no out-slot, no custody return).
   - Every overwritten formal is verified unshadowed
     (`every_reference_is_the_formal`) and unrebound (`unrebound`: no
     assignment, compound assignment, increment, decrement, or address-of) in
     the function's Clang AST (`StatementIndex::read`).
2. **Summary publication (`legacy_summary.rs`, `member_store_retention.rs`).**
   - The summary is installed via `insert_retaining` as a `RetainingContract`
     carrying only `overwritten_paths` (empty retentions), withheld from the
     ordinary function map so no consumer unaware of overwrites reads plain
     `Borrowed`.
   - `member_store_retention::framed` ignores neutral-init summaries so rule
     70's path-stability framing is unchanged.
3. **Call-site discharge (`legacy_retained_by.rs`).**
   - At parse time (`retaining_call`), every overwritten formal's actual must
     be `&local` for a single automatic, non-pointer, non-array, non-volatile
     local aggregate (`one_automatic_object` and `every_reference_is`). Any
     other actual (tracked owner `q_alloc()`, formal pointer, global, `static`
     local, pointer variable) returns `None`, falling through to
     `call to uncontracted function \`...\`` and preserving rule 10v's gate
     and pinned tests byte-for-byte.
   - On the flow (`apply`), `decide_call(UntrackedAggregate, carried)` admits
     only when `local` is absent from `state.pointers`, no place rooted at
     `local` carries a target or `unknown`, `local` holds no active retention
     (`HeldBy::Frame`) or callback registration (`RegistryKey::Frame`), is not
     an in-place custody storage witness, and holds no descriptor cell. Any
     failing check refuses fail-closed (`retention-undecided`); when admitted,
     bindings rooted at `local` are forgotten (rule 10v event 2) and caller
     custody is preserved identically.

## Rule identity and Lean theorems

- **Rule:** gateway rule **116** (`docs/agents/rules/116.md`, rendered into
  `docs/agents/gateway.md#constraint-116` and `docs/agents/README.md` by
  `scripts/gen_rule_docs.py`). No `registry.toml` placement was added or moved.
- **Lean module:** `proof/QCore/NeutralInitSummary.lean`, audited by
  `proof/AuditNeutralInitSummary.lean` (registered in `proof/QCore.lean` via
  `scripts/gen_lean_roots.py`).
- **Audited theorems (10, standard axioms only, zero placeholders):**
  - `neutral_constant_is_rule_10v_neutral`
  - `formal_pointer_not_neutral_constant`
  - `decision_vectors_hold` (mechanically bound to `neutral_init_summary::DECISION_VECTORS`)
  - `admitted_iff_untracked_aggregate_carrying_nothing`
  - `clearOverwritten_eq_self_of_no_member`
  - `apply_admitted_preserves_caller_custody`
  - `apply_admitted_requires_untracked_clean_aggregate`
  - `tracked_owner_is_refused`
  - `formal_pointer_is_refused`
  - `aggregate_holding_custody_is_refused`

## `src/flb_json.c` observation (before vs after)

Measured with the single-file `src/flb_json.c` slice of `fluent-bit-core-throttle`
under `quirin-audit current --function-linker` (`private/probe-base/` vs
`private/probe-after/`):

| Function | Before (`7d7f585b2`) | After (rule 116) | Remaining blocker(s) |
|---|---|---|---|
| `flb_json_yyjson_init_alc` | `Safe` (no summary) | `Safe` (neutral-init summary published) | none |
| `flb_json_tree_read` | `Unknown` (`flb_json_yyjson_init_alc` + `yyjson_read_opts`) | `Unknown` (**`flb_json_yyjson_init_alc` cleared**; only `yyjson_read_opts` left) | `yyjson_read_opts` contract requires literal `0` for `flg` and `alc_ptr` (`&allocator` custom allocator) |
| `render_msgpack_document_yyjson` | `Unknown` (`flb_json_yyjson_init_alc` + 6 others) | `Unknown` (**`flb_json_yyjson_init_alc` cleared**; 6 others left) | `yyjson_mut_doc_new` / `yyjson_mut_write_opts` (`alc == 0`), `msgpack_to_yyjson_mut`, `yyjson_mut_doc_set_root` (`retention-undecided`) |
| `render_mutable_document_yyjson` | `Unknown` (`flb_json_yyjson_init_alc` + 6 others) | `Unknown` (**`flb_json_yyjson_init_alc` cleared**; 6 others left) | `yyjson_mut_doc_new` / `yyjson_mut_write_opts` (`alc == 0`), `mutable_to_yyjson_mut`, `yyjson_mut_doc_set_root` (`retention-undecided`) |
| `flb_json_prettify` | `Unknown` (`flb_json_yyjson_init_alc` + widening/loop/yyjson/`json_append_indent`) | `Unknown` (**`flb_json_yyjson_init_alc` cleared**) | alias-set widening (>8 targets), `yyjson_read_opts` / `yyjson_write_opts` (`&allocator`), `json_append_indent`, loop re-acquisition |

All 30 Monkey units in the same slice were unchanged (`Safe=117 Pending=0
Unknown=309 Unsafe=5` total across all 31 units). Full `fluent-bit-core-throttle`
unit measurement is left to the integrator on `integrate/r134`.

## Gate table (measured on commit `52a297e26`)

| Command / Step | Exit | Counts / Notes | Log / Receipt |
|---|---:|---|---|
| `gate_scope.py --base 7d7f585b2 --out private/gate-2` | 1 | Base `7d7f585b2` defects only (below) | `private/gate-2/gate.json` |
| — `[submodules]` | 0 | 1 submodule clean | `private/gate-2/submodules.log` |
| — `[fmt]` | 0 | clean | `private/gate-2/fmt.log` |
| — `[clippy]` | 101 | **Base `7d7f585b2` defect:** `crates/qcore-c-gateway/tests/contract_dependencies.rs:113` missing `characterised_touched` & `member_release_actuals` on `LegacyInstruction::ContractCall` | `private/gate-2/clippy.log` |
| — `[rust-suite]` | 101 | Blocked by same base compile error in `contract_dependencies.rs:113` | `private/gate-2/rust-suite/summary.json` |
| — `[probe-reevaluation_probe]` | 0 | clean | `private/gate-2/probe-reevaluation_probe.log` |
| — `[probe-reevaluation_followup]` | 0 | clean | `private/gate-2/probe-reevaluation_followup.log` |
| — `[lean]` (`check_lean_audits.py`) | 0 | 591 audits passed (incl. `AuditNeutralInitSummary.lean`) | `private/gate-2/lean.log` |
| — `[python]` (`unittest discover -s scripts/tests`) | 1 | 860/861 passed; 1 **base `7d7f585b2` defect:** `test_every_directory_literal_is_declared` (`libcurl_user_crate_versions.rs:418`, `composable_provider_settings.rs:221`) | `private/gate-2/python.log` |
| `cargo clippy -p qcore-c-gateway --lib --test member_store_retention --test cg11_pointer_stores -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261209T113144Z-2946607-build.json` |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --test member_store_retention --test cg11_pointer_stores -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261209T113153Z-2947107-build.json` |
| `cargo test -p qcore-c-gateway --lib --test member_store_retention --test cg11_pointer_stores` | 0 | 1714 lib + 12 `cg11_pointer_stores` + 8 `member_store_retention` passed, 0 failed, 2 ignored | `private/gate-slot/20261209T113248Z-2948346-build.json` |
| `llp64_fixture_scan.py` (changed test files) | 0 | 0 counted, 0 found | stdout |
| `apply_amendments.py integration-amendments.json --check` | 0 | valid (`quirin-amendments/2`) | stdout |

## Files likely to conflict

- Generated files (regenerate on merge): `docs/agents/gateway.md`,
  `docs/agents/README.md` (`gen_rule_docs.py`), `proof/QCore.lean`
  (`gen_lean_roots.py`), `docs/reports/INDEX.md` (`build_docs_index.py`).
- Shared gateway files: `crates/qcore-c-gateway/src/lib.rs`,
  `crates/qcore-c-gateway/src/legacy_summary.rs` (localized edits around the
  rule-70 arm and `has_pointer_store` gate).

## Follow-ups

- **Base `7d7f585b2` test fix (for integrator):**
  1. `crates/qcore-c-gateway/tests/contract_dependencies.rs:113` is missing
     fields `characterised_touched` and `member_release_actuals` in
     `LegacyInstruction::ContractCall`.
  2. `scripts/gate_scope_walkers.json` is missing directory-literal entries for
     `crates/qcore-audit/tests/libcurl_user_crate_versions.rs:418` (`providers`)
     and `crates/qcore-contract/tests/composable_provider_settings.rs:221`
     (`third_party`).
- **Custom-allocator `yyjson_*` contracts:** `flb_json_tree_read`,
  `render_msgpack_document_yyjson`, `render_mutable_document_yyjson`, and
  `flb_json_prettify` pass `&allocator` (initialised by
  `flb_json_yyjson_init_alc`) to `yyjson_read_opts`, `yyjson_write_opts`,
  `yyjson_mut_doc_new`, and `yyjson_mut_write_opts`, whose current contracts in
  `quirin-provider-yyjson` require `resource_literal_argument(alc[_ptr], 0)`.
