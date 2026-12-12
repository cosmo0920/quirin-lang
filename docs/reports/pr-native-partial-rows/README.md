# `PR-NATIVE` — CT09 C struct layout proof and CT50 numeric address-reuse custody proof

**Increment paragraph.** **PR-NATIVE** (CT09 C struct layout proof and CT50 numeric address-reuse custody proof; [report](../../reports/pr-native-partial-rows/README.md)). Closes **CT09**'s partial-row gap (`CT09-PROOF-LAYOUT-UNPROVED`, retired) and narrows **CT50**'s (`CT50-PROOF-ADDRESS-REUSE-UNPROVED`, amended to the OS-level `MAP_FIXED_NOREPLACE` / C-to-Lean constraint-28 trust boundary) with zero changes under `crates/*/src` or `compiler/src` and zero existing digests moved. Added `proof/QCore/Ct09RecordLayout.lean` + `AuditCt09RecordLayout.lean` (16 audited theorems over `QCore.SourceRecord`, `QCore.Ct09RecordFields`, and `QCore.UnionArmLayout` proving pairwise byte-range disjointness, spatial containment, and endianness-independent designated-initializer separation on Clang's layout of CT09's emitted `struct qcore_record_Point`, identical across LP64 and LLP64: `sizeof = 12`, `align = 4`, `f_x [0,4)`, `f_y [4,8)`, `f_weight [8,12)`, fingerprint `9307735255504017746`) and bound it to Clang's `-fdump-record-layouts-complete -fdump-record-layouts-canonical` output on CT09's actual emitted C in `compiler/tests/ctp4_proof_legs.rs` via `qcore_c_gateway::link_call_type::record_layouts` under `tool_gate: ["clang"]` (Clang's layout report is a constraint-28 trust premise). Added `proof/QCore/Ct50AddressReuse.lean` + `AuditCt50AddressReuse.lean` (11 audited theorems over `QCore.Ct50LifetimeIdentity` proving that numeric address equality across disjoint generation lifetimes cannot confuse custody for any shared address `a`, and modeling CT50's pinned `REUSED_ADDRESS` native stderr transcript, fingerprint `14332671715939105172`) and bound it in `compiler/tests/ct50_proof_leg.rs` without extending F02's `Event` alphabet. Regenerated `proof/QCore.lean`, updated `docs/reevaluation/ct_manifest.json` (CT09 and CT50 only), `compiler/tests/ct_corpus.rs`, `scripts/ct_stage_summary.py`, and `docs/reviews/r0_3/acceptance.json`, superseding `docs/reports/ctp-4-sequential-bitfield-atomic/ct_stage_evidence.json` (CT09) and `docs/reports/ct-proof-leg-3/ct_stage_evidence.json` (CT50) by declaration without editing them (constraint 21).

---

## 1. Probe results

### CT09 (`CT09-PROOF-LAYOUT-UNPROVED`)

- **Scenario / expected**: `"Distinct ordinary struct fields"` / `"Accept only after layout/access proof"` (`sequential` route, `compiler/tests/fixtures/ct/CT09/case.qr`).
- **What the prior leg proved (`QCore.Ct09RecordFields`, card `CTP-4`)**: source-level record type formation (`admitType`), total construction (`construct`), and distinct field projection (`two_distinct_fields_read_their_own_values`, `projection_returns_what_construction_supplied`) for `Point { x: i32, y: i32, weight: i32 }` and both constructed values `p` and `q`, pinned by `ct09_record_digest = 280867379245354406`.
- **What was missing**: proof that the emitted C struct (`struct qcore_record_Point { int32_t f_x; int32_t f_y; int32_t f_weight; };`) and its designated initializers keep the three fields' byte ranges pairwise disjoint and within the struct, so projecting one field reads only its own bytes. Previously only `run_sequential_sanitized`'s byte comparison observed this.
- **What was needed**: a Lean byte-range layout and designated-initializer model (`QCore.Ct09RecordLayout` reusing `QCore.UnionArmLayout.Range` / `write` / `read`) bound to Clang's own `-fdump-record-layouts-complete -fdump-record-layouts-canonical` output on CT09's **emitted C** via the existing public reader `qcore_c_gateway::link_call_type::record_layouts`, under `tool_gate: ["clang"]`.
- **Outcome**: **Discharged (row is now full)**. `CT09-PROOF-LAYOUT-UNPROVED` is retired, and CT09 is removed from `docs/STATUS.md`'s partial-row list via `status_edits`.
- **Target ABIs**: `int32_t` is 4 bytes with 4-byte alignment on both LP64 (Linux/macOS) and LLP64 (Windows), so `struct qcore_record_Point` has identical layout (`sizeof = 12`, `align = 4`, `f_x` at 0, `f_y` at 4, `f_weight` at 8) across both ABIs.
- **Trust-boundary premise (constraint 28)**: Clang's `-fdump-record-layouts-complete` report is trusted to match the layout Clang uses when compiling CT09's emitted C, and Rust-to-Lean correspondence is maintained by review and cross-checked by `ct09_layout_fingerprint`.

### CT50 (`CT50-PROOF-ADDRESS-REUSE-UNPROVED`)

- **Scenario / expected**: `"New lifetime reuses old numeric address/descriptor"` / `"Old capability cannot authorize new identity"` (`task` route, `compiler/tests/fixtures/ct/CT50/case.qr`).
- **What the prior leg proved (`QCore.Ct50LifetimeIdentity`, card `CT-PROOF-LEG-3`)**: over the F02 generation alphabet (`stale = 1`, `fresh = 2`), both generations are allocated and released once, the old lifetime closes before the new one opens (`List.Sublist [staleAllocation, staleRelease, freshAllocation] t`), no fact uses `stale` (`t.countP isStaleUse = 0`), the sole read names `fresh` carrying `42` inside `fresh`'s lifetime, and every F02-admitted rendering is `referenceRun` itself (`ct50_trace_digest = 1699395409980170611`).
- **What was missing**: numeric address identity is absent from the F02 alphabet, so nothing in Lean modeled shared numeric addresses across disjoint lifetimes or bound the native `MAP_FIXED_NOREPLACE` transcript (`MAP 1 / UNMAP 1 / MAP 2 / REUSED_ADDRESS / UNMAP 2 / RUN_CLEAN 2`) to the custody proof.
- **What was needed**: a conservative Lean address-and-capability layer beside `QCore.Ct50LifetimeIdentity` (leaving F02's `Event` alphabet and all existing digests untouched) proving that numeric address equality across disjoint generations cannot confuse custody for any shared address `a`, plus an observation-to-model binding to `expected.json`'s pinned `REUSED_ADDRESS` native stderr transcript.
- **Outcome**: **Partially closed; remaining gap recorded as a permanent trust-boundary premise**. `CT50-PROOF-ADDRESS-REUSE-UNPROVED` is amended: what remains unproved is that the Linux kernel's `mmap(MAP_FIXED_NOREPLACE)` actually reuses the numeric address at runtime and that the emitted C + `reused_mapping.h` faithfully implement the model — a native OS observation (`run_native_task_scenarios`, `host_gate: ["linux"]`) and constraint-28 trust-boundary premise.

---

## 2. File-by-file changes

No files under `crates/*/src` or `compiler/src` were modified.

- `proof/QCore/Ct09RecordLayout.lean` (new): general C struct layout validity and designated-initializer separation theorems over `QCore.UnionArmLayout` (`Bytes`, `Range`, `write`, `read`), instantiated on `ct09PointLayout` (`struct qcore_record_Point`), with 4 negative controls and `ct09_layout_fingerprint = 9307735255504017746`.
- `proof/AuditCt09RecordLayout.lean` (new): `#print axioms` audit for all 19 definitions and theorems in `QCore.Ct09RecordLayout`.
- `proof/QCore/Ct50AddressReuse.lean` (new): conservative numeric-address and capability non-confusion layer over `QCore.Ct50LifetimeIdentity`, plus `TranscriptEvent` / `transcriptWitnessesDisjointReuse` modeling CT50's pinned `REUSED_ADDRESS` native transcript, 3 negative controls, and `ct50_address_reuse_fingerprint = 14332671715939105172`.
- `proof/AuditCt50AddressReuse.lean` (new): `#print axioms` audit for all 14 definitions and theorems in `QCore.Ct50AddressReuse`.
- `proof/QCore.lean` (regenerated via `python3 scripts/gen_lean_roots.py`): adds imports of `QCore.Ct09RecordLayout` and `QCore.Ct50AddressReuse`.
- `compiler/tests/ctp4_proof_legs.rs`: extends `ct09::run()` with unconditional negative layout controls, emitted-C `struct qcore_record_Point` / designated-initializer checks, and Clang-gated (`QCORE_CLANG` fail-closed) layout extraction via `qcore_c_gateway::link_call_type::record_layouts`, checking `layout_valid` and `CT09_LEAN_LAYOUT_FINGERPRINT = 9307735255504017746`. `CT09_LEAN_RECORD_DIGEST` is unchanged.
- `compiler/tests/ct50_proof_leg.rs`: extends `ct50_artifact_is_the_lean_proved_lifetime_identity_shape` to parse `CT50/expected.json`'s pinned `native_stderr`, verify `transcript_witnesses_disjoint_reuse`, `CT50_LEAN_ADDRESS_REUSE_FINGERPRINT = 14332671715939105172`, and capability non-confusion at shared addresses; adds `the_address_reuse_transcript_procedure_refuses_the_lean_named_mutations`. `CT50_LEAN_TRACE_DIGEST` is unchanged.
- `compiler/tests/ct_corpus.rs`: marks CT09's `proof` stage plan `.needing("clang")` in `derive_stage_plan` and appends `docs/reports/pr-native-partial-rows/ct_stage_evidence.json` to `EVIDENCE_FILES`.
- `docs/reevaluation/ct_manifest.json`: updates CT09 (`semantic_profile` and `proof.tool_gate: ["clang"]`) and CT50 (`semantic_profile`) only.
- `scripts/ct_stage_summary.py`: appends `docs/reports/pr-native-partial-rows/ct_stage_evidence.json` to `EVIDENCE_FILES`.
- `docs/reviews/r0_3/acceptance.json`: appends `docs/reports/pr-native-partial-rows/ct_stage_evidence.json` to `derived_from` and re-verifies with `scripts/ct_stage_summary.py --check`.
- `docs/reports/pr-native-partial-rows/ct_stage_evidence.json` (new): supersedes `docs/reports/ctp-4-sequential-bitfield-atomic/ct_stage_evidence.json` (CT09) and `docs/reports/ct-proof-leg-3/ct_stage_evidence.json` (CT50) by declaration without editing frozen archives (constraint 21).
- `docs/reports/pr-native-partial-rows/integration-amendments.json` (new): `quirin-amendments/2` record with `status_edits` for CT09 and CT50, retirement of `CT09-PROOF-LAYOUT-UNPROVED`, and amendment of `CT50-PROOF-ADDRESS-REUSE-UNPROVED`.
- `docs/reports/pr-native-partial-rows/README.md` (this report) and `docs/reports/INDEX.md` (regenerated).

---

## 3. Theorems added

### `QCore.Ct09RecordLayout` (`AuditCt09RecordLayout.lean`, 16 theorems)

- `write_preserves_other_fields`: under `layoutValid l = true`, writing one field's byte range preserves every other distinct field's read.
- `designatedInit_preserves_unlisted`: a designated-initializer suffix not naming field `f` leaves `f`'s bytes unchanged.
- `designatedInit_writes_each_field_to_its_own_range`: under `layoutValid l = true` and a duplicate-free `ByteInit`, every initialized field reads back its exact supplied bytes regardless of initializer order or initial memory `m0`.
- `designatedInit_distinct_fields_read_their_own_values`: corollary for any two distinct fields `f1`, `f2`.
- `designatedInit_only_writes_within_record`: no designated initializer modifies any byte at index `i ≥ l.totalSize`.
- `ct09_layout_fingerprint`: `layoutFingerprint ct09PointLayout = 9307735255504017746`.
- `ct09_layout_is_valid`: `layoutValid ct09PointLayout = true`.
- `ct09_layout_fields_pairwise_disjoint`: explicit pairwise disjointness and containment of `f_x` `[0, 4)`, `f_y` `[4, 8)`, `f_weight` `[8, 12)` within 12 bytes.
- `ct09_layout_matches_declared_fields`: C member names match `f_`-prefixed `QCore.Ct09RecordFields.ct09Point` fields.
- `ct09_p_designated_init_reads_own_values` / `ct09_q_designated_init_reads_own_values`: endianness-independent designated-initializer readback for `p` (`65, 66, 40`) and source-reordered `q` (`9, 2, 1`).
- `ct09_layout_only_writes_within_twelve_bytes`: spatial containment within 12 bytes.
- Negative controls: `overlapping_layout_is_refused`, `out_of_bounds_layout_is_refused`, `zero_size_field_is_refused`, `duplicate_member_layout_is_refused`.

### `QCore.Ct50AddressReuse` (`AuditCt50AddressReuse.lean`, 11 theorems)

- `distinct_generations_never_confuse_custody_at_same_address`: for any `g1 ≠ g2` and any `a : Address`, `authorizes ⟨g1, a⟩ g2 a = false`.
- `same_address_does_not_authorize_new_generation`: `authorizes ⟨stale, a⟩ fresh a = false` for all `a`.
- `same_generation_and_address_authorizes`: positive control `authorizes ⟨g, a⟩ g a = true`.
- `disjoint_lifetimes_with_reused_address_forbid_stale_access`: any trace satisfying `dischargesLifetimeIdentity` with `SameNumericAddress addrMap a` closes `stale` before `fresh`, has zero stale uses/reads, reads `fresh`, and forbids `(stale, a)` from authorizing `(fresh, a)`.
- `ct50_admitted_renderings_preserve_custody_under_address_reuse`: closure over every F02-admitted rendering of `referenceRun`.
- `ct50_transcript_witnesses_disjoint_reuse` / `transcript_implies_disjoint_address_reuse`: CT50's pinned 6-line native transcript satisfies the disjoint-reuse order predicate.
- `ct50_address_reuse_fingerprint`: `transcriptFingerprint ct50NativeTranscript = 14332671715939105172`.
- Negative controls: `transcript_without_reused_address_is_refused`, `transcript_with_overlapping_maps_is_refused`, `transcript_with_wrong_clean_count_is_refused`.

---

## 4. Findings

1. **`proof_leg_digests.rs::lean_by_case` enforces one digest value per case.** Adding a second `theorem ct09_...digest` with a different numeral would collide with `ct09_record_digest`, and changing an existing digest is forbidden. Naming the new pins `ct09_layout_fingerprint` and `ct50_address_reuse_fingerprint` preserves all 50 existing case digest pins (`50` Lean theorems / `51` Rust constants) unchanged while cross-checking the new Clang-derived layout and native transcript values.
2. **Existing `qcore_c_gateway::link_call_type::record_layouts` directly reads CT09's emitted C.** No changes under `crates/*/src` or `compiler/src` were needed to query Clang's `-fdump-record-layouts-complete -fdump-record-layouts-canonical` output on CT09's emitted C.

---

## 5. Files likely to conflict on merge

- `docs/reevaluation/ct_manifest.json` (CT09 and CT50 entries only)
- `docs/reviews/r0_3/acceptance.json` (`derived_from` append)
- `compiler/tests/ct_corpus.rs` (`derive_stage_plan` CT09 `.needing("clang")` and `EVIDENCE_FILES` append)
- `scripts/ct_stage_summary.py` (`EVIDENCE_FILES` append)
- `proof/QCore.lean` (regenerated by `python3 scripts/gen_lean_roots.py`)
- `docs/reports/INDEX.md` (regenerated by `python3 scripts/build_docs_index.py`)

---

## 6. Gate evidence

Measured tip: `36dc7ab14` (base `6eb6191b3`). An earlier scoped-gate attempt on `e61a1e5b4` (`private/gate/gate.json`, exit 1) failed only `clippy-qcore-compiler` (`EVIDENCE_FILES` array length `36` vs `37` in `compiler/tests/ct_corpus.rs`) while passing all other 7 steps (`lean` 634 audits, `python` 918 tests, `rust-suite` 13 units / 66 passed); `36dc7ab14` fixed the array length and passed all 8/8 steps below.

| Step | Command | Exit | Counts | Log / receipt |
|---|---|---|---|---|
| Scoped card gate | `sh .../env.sh python3 scripts/gate_scope.py --base 6eb6191b3 --out private/gate-2` | 0 | 8/8 steps passed | `private/gate-2/gate.json` |
| — `submodules` | `git submodule status --recursive` | 0 | 1 submodule clean | `private/gate-2/submodules.log` |
| — `fmt` | `cargo fmt --all -- --check` | 0 | clean | `private/gate-2/fmt.log` |
| — `clippy-qcore-audit` | `cargo clippy -p qcore-audit --test rule_switch_entry_points -- -D warnings` | 0 | 0 warnings | `private/gate-2/clippy-qcore-audit.log` |
| — `clippy-qcore-compiler` | `cargo clippy -p qcore-compiler --test ct50_proof_leg --test ct_corpus --test ctp4_proof_legs --test float_ieee_vectors --test proof_leg_digests -- -D warnings` | 0 | 0 warnings | `private/gate-2/clippy-qcore-compiler.log` |
| — `clippy-quirin-audit-plugin-measure` | `cargo clippy -p quirin-audit-plugin-measure --test chain ... -- -D warnings` | 0 | 0 warnings | `private/gate-2/clippy-quirin-audit-plugin-measure.log` |
| — `lean` | `python3 scripts/check_lean_audits.py` | 0 | **634 audits** (+2) | `private/gate-2/lean.log` |
| — `python` | `python3 -m unittest discover -s scripts/tests` | 0 | 918 tests, 0 failed, 0 skipped | `private/gate-2/python.log` |
| — `rust-suite` | `python3 scripts/run_test_binaries.py --targets ...` | 0 | 13 units, 13 summaries, 66 passed, 0 failed, 0 ignored | `private/gate-2/rust-suite/summary.json` |
| Windows-target Clippy | `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ctp4_proof_legs --test ct50_proof_leg --test ct_corpus --test proof_leg_digests -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261212T072712Z-1100085-build.json` |
| Amendments check | `python3 scripts/apply_amendments.py docs/reports/pr-native-partial-rows/integration-amendments.json --check` | 0 | valid (1 retired, 1 amended, 2 status_edits) | stdout |
| Report hygiene | `python3 scripts/check_report_hygiene.py` | 0 | passed | stdout |
| CT stage summary | `python3 scripts/ct_stage_summary.py --check` | 0 | mapped 50 / unmapped 0; depth `{'proof': 50}` | stdout |
