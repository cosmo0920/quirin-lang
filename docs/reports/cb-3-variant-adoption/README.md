# CB-3: adoption through `object_from_variant`

Card CB-3 of the custody-breakage set (USER DIRECTION 2026-12-14, "We have
some custody breakage paths so we need to fix them."), evaluation row 6
(`copy_object`, `plugins/processor_fts/fts_logs.c`). Base `31a4bc13c`. Gateway
rule **74aa**, Lean module `QCore.UntrackedMemberStore`. Prediction:
[PREDICTION.md](PREDICTION.md), committed before the implementation.

## Increment

**CB-3 (gateway rule 74aa).** Fluent Bit's `object_from_variant` stores its
formal with `obj->variant = v` into the object it creates and returns. O04-B08
admitted the store, but the body never binds `v`, so `classify_value` read it
as `StoredValue::Untracked` and the store lowered to an identity-free
`AggregateStore`. W4 then published `Borrowed(v)` with an `Owned(nullable)`
result. `copy_object` kept `v`'s obligation after the call and was a
provisional leak of the variant its returned object owns. A caller that
released `v` after a successful call and then destroyed the object (a double
release when the destructor frees the member) was `Safe`. Rule 74a records
that a formal stored into the body's own result is never derived. That
refusal held on rule 10v's route only. Rule 74aa enforces it on the B08 route:
a body with an admitted pointer-member store of a pointer it never binds
publishes no derived summary, so every caller sees an uncontracted callee.
The change only refuses: the wrong leak leaf becomes a named refusal, and the
`Safe` double release becomes `Unknown`. The positive reading of the adoption
is follow-up CUSTODY-BREAKAGE-HELPER-ADOPTION.

## 1. Reproduction and attribution

See [PREDICTION.md](PREDICTION.md) for the full attribution. In short:

- **Route:** `current`, group `fluent-bit-plugin`
  (`contract/profiles/fluent-bit/plugin-selection.json`), unit
  `plugins/processor_fts/fts_logs.c` at Fluent Bit `26af7778b95`. The
  evaluation's HEAD lines 953 and 963 are the same lines at `26af7778b95`.
- **Leak leaf:** `Leak { acquisition_line: 953 }` at the exit `return obj;`
  (963), reported by the custody work list (`report_leaks`) after the call
  `obj = object_from_variant(v)` was lowered under the derived W4 summary.
- **Why the transfer is missed:** the derived summary
  (`legacy_summary.rs::observations_match_class`) is validated with `v`
  unbound. The store `obj->variant = v` is an `AggregateStore` that links
  nothing, so the body validates as `Safe` with `v` `Borrowed`. Rule 10v's
  summary gate (`has_pointer_store`) only looks at `PointerStore` nodes, which
  the B08 route never produces.

## 2. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/untracked_member_store.rs` (new) | `StoreClass`, `SummaryDecision`, `decide` (only `UntrackedPointer` withholds); `stores` reads every `BASE->FIELD = VALUE` whose destination `admitted_store` admits, that the finished CFG lowered to an `AggregateStore`, and whose value classifies (`classify_value`, the importer's own classifier) as an untracked pointer into a pointer member; `withholds` is the W4 gate's question. |
| `crates/qcore-c-gateway/src/legacy_c.rs` | New `LegacyCfg::untracked_member_stores` (place to stored name, `serde` default, omitted when empty, so no existing CFG serialisation changes); hook in `build_function_cfg_with` after rule 118's settle. |
| `crates/qcore-c-gateway/src/legacy_summary.rs` | `observations_match_class` returns `false` when `withholds(&summary.cfg)`, beside rule 10v's gate. Every W4 route that funnels through it (ordinary, derived, keep-or-deliver, relational forwarding, the rule 70 and 116 retention summaries, recursion routes) is covered. |
| `crates/qcore-c-gateway/src/lib.rs` | Module registration. |
| `legacy_cfg_builder.rs`, `legacy_storage_duration.rs`, `legacy_joined_provenance.rs`, `tests/contract_dependencies.rs`, `tests/unit/{arm_obligations,legacy_c,legacy_settled_leak}.rs` | The new field in each `LegacyCfg` literal (`Default::default()`). |
| `crates/qcore-c-gateway/tests/untracked_member_store.rs` (new), `tests/locks/untracked_member_store.verdicts.lock` (new), `tests/fixtures/contracts/untracked_member_store.qv` (new) | Locked suite, 12 cases (section 3). |
| `crates/qcore-c-gateway/tests/unit/untracked_member_store.rs` (new), `tests/vectors/untracked_member_store.vectors.json` (new) | Single-source decision vectors and the decision table test. |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Adversarial case `untracked-member-store-adopted-then-released`; rule 74aa's entry point. |
| `proof/QCore/UntrackedMemberStore.lean`, `proof/AuditUntrackedMemberStore.lean` (new), `proof/QCore/Vectors/UntrackedMemberStoreVectors.lean` (generated), `proof/QCore.lean` (generated) | Lean parity (section 4). |
| `docs/agents/rules/74aa.md` (new), `docs/agents/gateway.md`, `docs/agents/README.md` (generated) | Rule text. |

No contract changed. No existing pinned verdict, lock, digest or vector
changed.

## 3. Fixture measurement (locked suite)

Base is the same tree with the gate disabled (a measurement-only switch, not
committed). Synthetic `um_*` contracts.

| Case | Base | Tip |
|---|---|---|
| `adopt_01` (`copy_object`'s shape, multi-line) | Unsafe `[leak, possibly-null obj returned under a non-null result mode]` | Unknown `[call to uncontracted function adopt]` |
| `adopt_02` (release `v` after success, then destroy the object) | **Safe** | Unknown `[unknown_alias:o, uncontracted adopt]` |
| `adopt_03` (`return adopt(v);` over a borrowed formal) | Safe | Unknown `[uncontracted adopt]` |
| `adopt_04` (the same store into a `void *` member) | Unknown `[possibly-null …]` | Unknown `[uncontracted adopt_opaque]` |
| `adopt_05` (`adopt_01` external, one line) | Unknown `[possibly-null …]` | Unknown `[uncontracted adopt]` |
| `helper_01` (the adopting body's own row) | Safe | Safe |
| `control_01` (the same store inline, value bound: field link) | Safe | Safe |
| `control_02` (scalar member helper) | Safe | Safe |
| `control_03` (null constant into the member) | Safe | Safe |
| `control_04` (unrelated leak) | Unsafe `[leak]` | Unsafe `[leak]` |
| `control_05` (leak on a path before the call) | Unsafe `[leak, possibly-null …]` | Unsafe `[leak, uncontracted adopt]` |
| `control_06` (inline owner released by a one-identity destructor) | Unsafe `[leak]` | Unsafe `[leak]` (P-B08-SHALLOW, follow-up part 2) |

`adopt_01` only reproduces the leak leaf when written over several lines like
the Fluent Bit source. On one line the leak shares the line of the
`possibly-null` refusal and is withdrawn (`adopt_05`).

`cargo test -p qcore-c-gateway` (build slot, before the lock sync): 4,931
passed, 1 failed. The failure was the new suite's lock before its first sync.
No existing gateway test or lock moved.

## 4. Lean parity

`QCore.UntrackedMemberStore` (audited in `AuditUntrackedMemberStore.lean`, no
`sorry`, no project axioms):

- `withholds_iff_untracked_pointer`: the gate withholds exactly for an
  untracked pointer; `a_linked_store_is_unchanged`.
- `borrowed_reading_accepts_a_double_release`: under the published `Borrowed`
  reading, a caller that releases `a` and then destroys the result counts one
  release while the program releases `a` twice.
- `borrowed_reading_reports_a_false_leak`: a caller that only destroys the
  result is a leak under the reading, while the program releases `a` exactly
  once.
- `the_readings_differ_exactly_by_the_destructor`: for every run, real
  releases = `Borrowed` releases + destructor runs.
- `withheld_summary_never_decides`: with the summary withheld, the caller
  verdict for the call is `unknown` for every run.
- `published_summary_calls_a_double_release_safe` and
  `published_summary_accuses_a_correct_caller`: the two base wrong answers
  stated as verdicts.
- `QCore.Vectors.UntrackedMemberStoreVectors.decision_vectors_hold`: the
  generated vectors, bound to Rust by `rule_74aa_decision_vectors_hold`.

## 5. Fluent Bit measurement

Narrow `current --selection` at Fluent Bit `26af7778b95` over
[run/selection.json](run/selection.json) (`fts_logs.c`, `labels.c`,
`otel_envelope.c`, group `fluent-bit-plugin`). Base binary built from
`31a4bc13c` (sha256 `8d2f7662…`), tip from `4f4c51f4b` (sha256 `2563d6b4…`;
the later commits change only tests, vectors, Lean and records, so the library
is the same). Both sides use the same tree's profile and contracts, the same
checkout (a pinned git checkout of `26af7778b95`, every file byte-identical to
`git show`), and compile database sha256 `134be867…`. The script is
[scripts/run-narrow.sh](scripts/run-narrow.sh) and the comparison is
[scripts/compare.py](scripts/compare.py), output in
[run/compare-26af7778.json](run/compare-26af7778.json). Report sha256: base
`4fd674bd…`, tip `081846dd…`. Both exited 0.

| Site | Base verdict and leaf | Tip verdict and leaf | Reason |
|---|---|---|---|
| `copy_object` (eval row 6) | provisional Unsafe: `leak: live obligation acquired at fts_logs.c:953` @ 963, plus `possibly-null obj returned under a non-null result mode` @ 963 | Unknown: `call to uncontracted function object_from_variant` @ 958 | rule 74aa withholds the helper's summary |
| `result_object` | Unknown (5 leaves) | Unknown, the same leaves with `possibly-null … @ 163` replaced by `uncontracted object_from_variant @ 158` | the same refusal; no verdict move |
| `empty_object` | Unknown (3 leaves) | Unknown, `possibly-null … @ 1123` replaced by `uncontracted object_from_variant @ 1118` | the same refusal; no verdict move |
| `object_from_variant` | Safe | Safe | the body's own row is unchanged |
| `metrics_add_kvlist` (true-positive control) | provisional Unsafe: `leak` 217 @ 223 | provisional Unsafe: `leak` 217 @ 223 | unchanged |
| `process_label_modification_kvlist_setting` (true-positive control) | provisional Unsafe: `leak` 305 @ 318 | provisional Unsafe: `leak` 305 @ 318 | unchanged |

Totals over the 98 function rows: base 10 Safe / 2 Pending / 83 Unknown / 3
Unsafe, tip 10 / 2 / 84 / 2. Units: `fts_logs.c` Unsafe -> Unknown, the
other two stay Unsafe. Exactly one row moved, `copy_object` Unsafe ->
Unknown, as predicted. No Safe row moved and no new Unsafe appeared.

**Runs that did not count.** The first base run refused before analysis:
`QI014` (`checkers/cmetrics-check` not a directory). The user-crate checker
packages had not been built in this worktree, and `providers/package.py
checkers` fixed that. The first tip run refused every unit as `stale-evidence`
because the checkout was a plain `git archive`, and the pinned-bytes check
reads `git show <revision>:<file>` in the checkout. It was rerun after turning
the archive into a git checkout of `26af7778b95` (`git init`, then `git fetch`
of that one commit from the user's repository; nothing was written there).

**Live measure routes.** The live routes (`corpus`, `twelve-home`, `system`,
`slice`) were not run: they hold no `processor_fts` unit, and on this host
the queue was hours deep. The prediction's `none` for them is unmeasured.
Every movement this rule can make there is fail-closed: a caller of a helper
that stores an untracked pointer into a tracked aggregate goes from Safe or
Unsafe to Unknown.

## 6. Findings

1. **Rule 74a's refusal was not enforced on the B08 route (soundness).** A
   formal stored into the body's own result could be read `Borrowed` whenever
   the store reached O04-B08 before rule 10v. This made `adopt_02`'s double
   release `Safe`. Rule 74a's own fixture (`p = q_alloc(); p->member = member`
   without a null test) was refused for another reason, so its pin did not
   show the gap. Recorded on CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT.
2. **`cfl_object_destroy`'s contract releases one identity.** Its body frees
   `o->variant` (`cfl_object.c:159-170`), but the declaration states only
   `resource_released(o, nullable)`. An object holding a field-linked variant
   is therefore reported as a residual when it is destroyed (P-B08-SHALLOW,
   `control_06`). This is part 2 of CUSTODY-BREAKAGE-HELPER-ADOPTION. It is
   not edited here: a member-path declaration is withheld from the plain
   function map, so it needs a census of its callers first.
3. **Upstream note (not custody).** `object_from_variant` sets
   `obj->type = CFL_OBJECT_KVLIST` whatever the variant's type, including for
   `copy_object`'s copies of non-kvlist values. This is an upstream defect
   outside this card. Fixing Fluent Bit is out of scope.

## 7. Follow-ups

- Registered **CUSTODY-BREAKAGE-HELPER-ADOPTION**: the positive adoption
  reading (derived adoption summary plus call-site field link and result null
  edge) and the destructor's member release.
- Amended **CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT** with finding 1.
- Checked and left unchanged: BODY-SUMMARY-SAME-UNIT-EFFECTS (out stores and
  container releases) and CMT-MAP-OPTS-CONTRACT-ADOPTION (cmetrics map and
  opts declarations). Neither covers this shape.

## 8. Files likely to conflict

`crates/qcore-c-gateway/src/legacy_c.rs` (the `LegacyCfg` field and one hook),
`legacy_summary.rs` (one gate line in `observations_match_class`), every
`LegacyCfg` literal listed above, `tests/fixtures/adversarial_never_safe.json`,
`tests/support/rule_entry_points.rs`, and the generated `proof/QCore.lean`,
`docs/agents/gateway.md` and `docs/agents/README.md`. A card that adds another
`LegacyCfg` field touches the same literals. Resolve generated files by
rerunning their generators.

## 9. Gate

Scoped card gate `sh …/private/toolchain/env.sh python3 scripts/gate_scope.py
--base 31a4bc13c --out private/gate` at `4b908ff1c` (log `private/gate-run.log`,
`private/gate/gate.json`), exit 1:

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| lean (`check_lean_audits.py`) | 0 | 658 audits |
| python | 1 | 933 tests, 1 failure: `test_report_hygiene` stale `docs/reports/INDEX.md` (this report directory had no index row yet) |
| rust-suite | 0 | 767 units, 11,145 passed, 0 failed, 25 ignored |
| reevaluation probes | 0, 0 | |

The records commit regenerates the index (`scripts/build_docs_index.py`).
Afterwards `python3 -m unittest discover -s scripts/tests` passes (933
tests, OK) and `check_report_hygiene.py` passes. An earlier gate attempt
(`private/gate-attempt1`) was stopped after its Python step flagged the rule's
enrollment (single-source vectors, the adversarial case, the entry point). The
enrollment commit fixed that.

Other checks: `cargo clippy -p qcore-c-gateway --all-targets --target
x86_64-pc-windows-msvc -- -D warnings` 0; `cargo test -p qcore-c-gateway`
(before the lock sync) 4,931 passed, 1 failed (the unsynced new lock);
`gateway_verdicts.py check --base 31a4bc13c` 0 (14 locks); `gen_decision_vectors.py
--check` 0; LLP64 fixture scan 0 counted; `apply_amendments.py --check` 0.
