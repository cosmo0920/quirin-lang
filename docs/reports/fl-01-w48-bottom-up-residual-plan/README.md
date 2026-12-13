# FL-01: string-keyed removed-selection frames (W48-BOTTOM-UP-RESIDUAL-PLAN, first slice)

Card FL-01 takes the first sound slice of the effort-L follow-up
`W48-BOTTOM-UP-RESIDUAL-PLAN`. Of that entry's open residuals (logger,
scheduler, string-keyed cJSON membership and object `Removed`-result transport,
richer summaries, source and truth boundaries), it closes the **object
`Removed`-result transport for the four cJSON object wrappers' own rows**.
Gateway rule 33 gains checked string-keyed frames.
`cJSON_DetachItemFromObject`, `cJSON_DetachItemFromObjectCaseSensitive`,
`cJSON_DeleteItemFromObject` and `cJSON_DeleteItemFromObjectCaseSensitive`
move Unknown → Safe. Each is conditional on the detach declaration's
`detach_list_representation` premise and on the keyed lookup's
borrowed-from declaration. No caller of a keyed frame expands, so caller-side
string-key membership stays open.

Base `56f0bf31b`. Branch `card/fl-01-w48-bottom-up-residual-plan`. Implementation
tip `f6c7619d1`. Gateway rule [33](../../agents/gateway.md#constraint-33) is the
authority.

## Increment

FL-01 (2026-12-13, base `56f0bf31b`, implementation tip `f6c7619d1`) extends
gateway rule 33 with checked string-keyed removed-selection frames. A keyed
detach `F` is `{ R *T = W(P, K); return D(P, T); }`, where `W` is the exact
wrapper `{ return L(P, K, 0|1); }` over the exact read-only
`child`/`next`/`string` lookup `L` (`get_object_item`). A keyed release `G`
is `X(F(P, K));`. Both need the same contracts in force as the indexed frames.
The frame is admitted only through `accept_keyed_frame`, which requires all
eight of its facts. Its own row is decided under rule 33's selection entry.
Callers never expand (`caller_expands(Keyed) = false`), and no contract is
published. A fresh BASE/TIP `quirin-audit current` run over the pinned `cJSON.c` and its only production caller unit moves exactly these four rows Unknown → Safe (cJSON.c 42 → 46 Safe of 113). No other row, diagnostic, dependency or NULL dictionary changes; the pinned corpus route was not run. `QCore.KeyedRemovedSelection` adds 15 audited
theorems: a keyed selection is a chain member, and detach and delete move
exactly that member. Its frame and selection vectors are bound to Rust, and
so are the `callerExpand` arms.

## What changed, file by file

The earlier session made the first commit (`6bc50ee6f`) and left the
Clippy fix uncommitted (committed here as `85650c76b`). This session adds the
binding refactor `803c91cae` and the production flag fix `f6c7619d1`. All
four are reviewed below.

- `crates/qcore-c-gateway/src/legacy_lookup.rs`: `read_keyed`, the
  exact read-only keyed lookup frame. It matches the whole body of
  `get_object_item` after renaming the formals and cursor and normalizing
  NULL. The two comparators may be any identifier other than the formals,
  the cursor, the function and the field names. The parent must be a
  pointer to a single complete record. That record must declare exactly
  `struct T *child`, `struct T *next` and `char *string`. The flag must be
  an integer, and the result must be the record pointer. `read_keyed_wrapper`
  matches the exact two-parameter wrapper `{ return L(P, K, F); }` over
  such an `L` with the same record. `F` is `0` or `1`, or since `f6c7619d1`
  that literal cast to an integer type, `((T)0)` or `((T)1)`. That is how the
  preprocessor prints cJSON's `false` and `true`.
- `crates/qcore-c-gateway/src/legacy_selection.rs`: `keyed_signature`,
  `keyed_detach_shape`, `keyed_release_shape`, `keyed_detach_frame`, the
  three-argument borrowed-from check `borrowed_keyed_lookup_3` and
  `typed_record`. `frame` tries indexed `F`, keyed `F`, indexed `G` and
  keyed `G`, in that order. `pristine` also admits read-only
  `ArgumentReads` whose only pointer bases are the frame's owner and key
  formals, with no names or places. `803c91cae` makes `keyed_detach_frame`
  assemble `KeyedFrameFacts` and admit the frame only through
  `accept_keyed_frame`. Before that, the same checks ran inline beside an
  unused copy of the bound function. The admitted set is unchanged.
- `crates/gateway-rules/rule-33-removed-selection/src/lib.rs`: this file
  adds `SelectionKind` (`Frame.kind`), `keyed_detach_body`, the keyed
  `own_body` arms, `KeyedFrameFacts` and `accept_keyed_frame`, the finite
  model `keyed_selection`, and the vector tables `KEYED_FRAME_VECTORS` and
  `selectionVectors`. `803c91cae` replaces the unused `keyed_caller_expand()`
  with `caller_expands(kind)`, which `caller_statement` now consults. A new
  unit test binds it to Lean's `callerExpand` arms.
- `crates/qcore-c-gateway/tests/detach_wrapper_composition.rs` and
  `rule33_switch.rs`: the four object wrappers are now expected Safe on the
  retained production cJSON frame, under the production `cjson.qv`
  contracts. They are Unknown with rule 33 off, each with its pre-rule
  refusal. The mutation controls are below. `f6c7619d1` restores the retained
  frame fixture (`cjson_wrapper_frame.h`) to the production text: its two
  lookup wrappers had a bare `0` and `1`, where `clang -E` of the pinned
  compile command prints `((cJSON_bool)0)` and `((cJSON_bool)1)`. Every other
  retained function and the record are byte-identical, after whitespace, to
  that preprocessed output.
- `proof/QCore/KeyedRemovedSelection.lean`, `proof/AuditKeyedRemovedSelection.lean`,
  `proof/QCore.lean` (one import, generated), `crates/gateway-rules/registry.toml` and
  `gateway_rule_registry.rs` (rule 33's Lean modules),
  `docs/agents/rules/33.md` and the generated `docs/agents/gateway.md` and
  `docs/agents/README.md` (router row).

No change under `compiler/src`. The changes under `crates/*/src` are the new
rule behaviour itself, and `803c91cae` is a behaviour-preserving binding
refactor on top of it.

## Theorems (`QCore.KeyedRemovedSelection`, 15, all audited)

`keyedLookup` models `get_object_item`'s scan. The case-sensitive scan stops at a NULL key,
and the case-insensitive one uses ASCII folding.

| Theorem | Statement |
|---|---|
| `null_key_selects_nothing` | a NULL key selects nothing |
| `keyed_selected_is_a_member` | every non-NULL selection is a child on the chain: the caller prerequisite |
| `detach_result_is_keyed_selection` | keyed `F` returns exactly the selection |
| `no_keyed_selection_moves_nothing` | with no selection the state is unchanged |
| `keyed_selected_child_leaves_parent_custody` | the selection leaves `children` and enters direct custody |
| `keyed_detach_preserves_other_children` | every other child keeps its membership |
| `keyed_detach_does_not_allocate_or_release` | `live` and `parent` are unchanged |
| `keyed_detach_inventory_is_preserved` | when the chain lists the parent's children, the identity inventory is unchanged |
| `keyed_delete_releases_exactly_the_selection` | keyed `G` releases exactly the selection |
| `keyed_delete_without_selection_changes_nothing` | with no selection `G` changes nothing |
| `keyed_delete_leaves_no_obligation_for_the_child` | the released child is in no custody set and not live |
| `caller_expand_iff_indexed` | a caller expands only an indexed frame |
| `accept_keyed_frame_needs_every_fact` | admission holds exactly when all eight facts hold |
| `frame_vectors_hold`, `selection_vectors_hold` | the shared vector tables evaluate as listed |

The transition reuses `QCore.DetachSameItem` and `QCore.RemovedSelection.releaseResult`.
The axiom prints use only `propext`, `Classical.choice` and `Quot.sound`.
`frame_vectors_hold` depends on none of them. There is no `sorry`, no `admit`
and no project axiom.

## Rust binding and controls

- **Vectors.** `lean_keyed_frame_vectors_match_the_rust_decision` reads
  `frameVectors` from the Lean source and runs `accept_keyed_frame`, which
  the production `keyed_detach_frame` now calls.
  `lean_keyed_selection_vectors_match_the_rust_model` binds
  `selectionVectors`. The new `lean_caller_expand_matches_the_rust_decision`
  binds `callerExpand`'s two arms to `caller_expands`, which
  `caller_statement` consults.
- **Positive control.** `retained_frames_promote_exactly_the_two_array_wrappers`
  (now the array and object wrappers): on the retained production frame,
  all four object wrappers are Safe with no diagnostic. The delete rows'
  CFGs call `cJSON_GetObjectItem[CaseSensitive]`, `cJSON_DetachItemViaPointer`
  and `cJSON_Delete`. `rule33_switch` pins the seven rows rule 33 admits.
  With rule 33 off they keep their pre-rule refusals: a return expression
  for `F`, and a nested `F` for `G`.
- **Negative controls** (`keyed_object_wrappers_mutations_and_callers_stay_fail_closed`).
  Each of these mutations refuses all four wrappers:
  - the lookup reads `object->next` instead of `object->child`;
  - the cursor advances from `object`;
  - the field is `const char *string`;
  - the comparator is given `name, name`;
  - the lookup is an `inline` definition;
  - the detach premise is renamed.

  Each of these refuses exactly that wrapper's detach/delete pair:
  - a wrapper flag `((cJSON_bool)2)`, `((float)0)` or the single-paren
    `(cJSON_bool)1`;
  - an `inline` `cJSON_GetObjectItem`;
  - an `inline` `F`. Four caller bodies,
  one per keyed wrapper, stay Unknown.
- The `cJSON_DetachItemViaPointer` row itself stays Unknown.

## Measurement

Fresh BASE/TIP run of the configured route `quirin-audit current` over two
units: librdkafka's vendored `cJSON.c`, which holds the four wrappers, and
`rdkafka_sasl_oauthbearer_oidc.c`, their only production caller unit. The run
selection is [`scripts/selection.json`](scripts/selection.json), and the
prepared pinned inputs are under `private/live-inputs/build/cycle19`.

- Source: Fluent Bit `66910c10a`.
- Clang: `/usr/lib/llvm-21/bin/clang`.
- Jobs: 2.
- No cross-unit link map.
- NULL projection on.
- Each side ran under `gate_slot.py audit`.

The BASE binary was built from a `git archive` of `56f0bf31b` and the TIP
binary from this worktree. The driver [`scripts/run-side.sh`](scripts/run-side.sh)
is the command as run, with its paths made parameters. The comparison is
[`scripts/compare.py`](scripts/compare.py), and the summary, with every
listed row's diagnostics and dependencies, is
[`artifacts/measurement.json`](artifacts/measurement.json).

| Side | Analyzer | Binary SHA-256 | cJSON.c rows Safe / Unknown | OIDC unit rows Safe / Unknown / Unsafe | Unsupported diagnostics |
|---|---|---|---|---|---|
| BASE | `56f0bf31b` | `38baefe3…7046df7e` | 42 / 71 | 3 / 22 / 3 | 495 |
| TIP (first) | `803c91cae` | `f800b9e2…99195249` | 42 / 71 | 3 / 22 / 3 | 495 |
| TIP | `f6c7619d1` | `9d019f06…8c024230` | **46 / 67** | 3 / 22 / 3 | **491** |

At `f6c7619d1`, exactly four rows move Unknown → Safe. Each loses its single
BASE leaf and depends on three things: `cJSON_DetachItemViaPointer`'s
declaration with its `detach_list_representation` hypotheses (`detach_chain`
… `detach_predecessor`), the `get_object_item` declaration, and the
`cJSON_GetObjectItem[CaseSensitive]` summary.

| Row | BASE | TIP |
|---|---|---|
| `cJSON_DetachItemFromObject` | Unknown: return expression (`cJSON.c:2298`) | **Safe** |
| `cJSON_DetachItemFromObjectCaseSensitive` | Unknown: return expression (`:2305`) | **Safe** |
| `cJSON_DeleteItemFromObject` | Unknown: nested `cJSON_DetachItemFromObject` (`:2310`) | **Safe**, also on `cJSON_Delete` |
| `cJSON_DeleteItemFromObjectCaseSensitive` | Unknown: nested `cJSON_DetachItemFromObjectCaseSensitive` (`:2315`) | **Safe**, also on `cJSON_Delete` |

No other row changes status, diagnostics or dependencies. The OIDC caller
unit is unchanged: it stays Unsafe, and its callers of
`cJSON_DeleteItemFromObjectCaseSensitive` keep their refusals because keyed
frames never expand. Across all 144 records the NULL dictionaries are
identical. Only the four rows' `custody` and `combined` fields move
(custody 45 → 49 Safe, combined 44 → 48 Safe). The `cJSON.c` unit stays
Unknown, now with 287 rather than 291 unsupported operations.
`cJSON_DetachItemViaPointer` and `get_object_item` stay Unknown on their own
bodies.

This is a static, conditional promotion. The runtime projection was not
run. In DETACH-RESULT-WRAPPER-COMPOSITION, the same
`detach_list_representation` premise left the array wrappers runtime-Unknown
in every loaded scenario (no envelope covers it), and the same outcome is
expected here.

## What stays open

- **Caller-side string-key membership.** No caller of a keyed frame expands,
  and none is promoted. The pinned corpus's only production callers are the
  `cJSON_DeleteItemFromObjectCaseSensitive` calls in
  `rdkafka_sasl_oauthbearer_oidc.c`. A caller transport needs key
  resolution: a literal key, and a proof that the parent's chain holds at
  most one matching child, or that the first match is the one the caller
  means. It stays in `W48-BOTTOM-UP-RESIDUAL-PLAN` and
  `DETACH-LOOKUP-MEMBERSHIP`.
- **Comparator effects.** `read_keyed` accepts any identifier as the two
  comparators (`strcmp` and `case_insensitive_strcmp` in cJSON). It does not
  check that they leave the `child`/`next` chain alone. That trust is the
  same one rule 13a already places in the `get_object_item` borrowed-from
  declaration (every return NULL or reached from the parent by member
  reads, with the loop-condition calls not read). This card states it in
  rule 33's page and does not discharge it. New follow-up
  `KEYED-LOOKUP-COMPARATOR-EFFECTS`.
- **The pinned corpus route (eight-home) was not run.** The shared host's
  audit queue held each audit-class job for 1.5 to 2.5 hours on this day, and
  one corpus side runs about two hours. The prediction is +4 Safe and
  −4 Unknown on the corpus, exactly these rows. No contract is published, no
  caller expands, and the two units above show no other change. That
  prediction is not a measurement. The integrator's landing measurement is
  the corpus figure.
- **`detach_list_representation`** stays a `DeclaredAssumption`
  (`DETACH-LIST-REPRESENTATION-CLOSURE`). The promoted rows rest on it.
- **The rest of `W48-BOTTOM-UP-RESIDUAL-PLAN`** is unchanged: the logger's
  own rows, the scheduler premises and callers, the twelve single-leaf
  bodies' named questions, the external callees, and the census
  quantities. This card claims no planner movement.

## Findings

- The earlier session's commit `6bc50ee6f` failed Clippy (`type_complexity`
  in a test table). The uncommitted fix it left is sound and was committed
  as `85650c76b`.
- In `6bc50ee6f`, the Lean-bound `accept_keyed_frame` and the caller
  decision `keyed_caller_expand` were not on the production path. The
  production checks ran inline, so the vectors bound copies of the
  decisions. `803c91cae` routes both decisions through the bound
  functions. This is behaviour-preserving: the same facts are required.
- The `pristine` widening (read-only `ArgumentReads` over the frame's own
  owner and key formals) also applies to indexed frames. In the measured
  units no indexed row moves: both array wrappers are Safe on both sides,
  with unchanged dependencies.
- **The first TIP measurement found the slice inert on production.** At
  `803c91cae` the fresh run moved no row. The unit tests had passed only
  because the fixture misspelled the flag (above). `f6c7619d1` fixes the
  reader and the fixture, and the measurement below is of that tip. The
  `803c91cae` side is kept in the artifact as `tip-803c91cae`.

## Files likely to conflict

- `docs/agents/gateway.md` and `docs/agents/README.md` (generated; rule 33).
- `proof/QCore.lean` (generated import).
- `crates/gateway-rules/registry.toml` and
  `crates/qcore-c-gateway/src/gateway_rule_registry.rs` (rule 33's `lean`
  list).
- `crates/qcore-c-gateway/src/legacy_selection.rs` and
  `legacy_lookup.rs`.
- `docs/STATUS.md` (Lean audit count, through `status_edits`) and the
  acceptance matrix's `validation.lean_audits`, which the integrator
  regenerates.

## Gate

Scoped card gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 56f0bf31b --out private/gate-4`, run at head `f6c7619d1` with no
`--full` or `--landing`. Because the diff reaches `qcore-c-gateway`, the
planner itself chose mode `full`. Record: [gate.json](gate.json). Logs:
`private/gate-4/` in this worktree.

| Step | Exit | Result |
|---|---:|---|
| submodules | 0 | `third_party/libevent` at `d82464a` |
| fmt | 0 | `cargo fmt --all -- --check` |
| clippy | 0 | `cargo clippy --all-targets -- -D warnings` |
| lean | 0 | **653** audits (652 at base, plus `AuditKeyedRemovedSelection.lean`) |
| python | 1 | 922 tests, 1 failure: `test_real_repository_passes_hygiene_and_index_checks`, stale `docs/reports/INDEX.md` because this report directory was still untracked; rerun after the records commit below |
| rust-suite | 0 | 760 units / 806 summaries, **11,075 passed, 0 failed**, 25 ignored |
| reevaluation probe, follow-up | 0, 0 | |

The suite's total wall time includes about 2 h 15 min waiting in the shared
audit queue.

Other commands:

- Windows-target Clippy: `CARGO_TARGET_DIR=private/win-target cargo clippy -p
  rule-33-removed-selection -p qcore-c-gateway --all-targets --target
  x86_64-pc-windows-msvc --keep-going -- -D warnings`, under `gate_slot.py
  build`, at `803c91cae`. Exit 0. `f6c7619d1` changes only `legacy_lookup.rs`
  matching and test text, and the gate's Linux Clippy passed there.
- Targeted tests at `f6c7619d1`: `cargo test -p qcore-c-gateway --test
  detach_wrapper_composition --test rule33_switch`, exit 0 (7 + 5 passed).
  Rule 33's crate tests at `803c91cae` (13 passed) are also in the suite above.
- LLP64 fixture scan over the changed test and fixture files: exit 0, 0 counted.
- `python3 scripts/gen_rule_docs.py --check`: exit 0 (309 rule files).
- `python3 scripts/apply_amendments.py
  docs/reports/fl-01-w48-bottom-up-residual-plan/integration-amendments.json
  --check`: exit 0.
- Python suite rerun after the records commit `d92d46f08`: `sh
  private/toolchain/env.sh python3 -m unittest discover -s scripts/tests`.
  Exit 0, 922 tests OK. Log: `private/python-rerun.log`.
