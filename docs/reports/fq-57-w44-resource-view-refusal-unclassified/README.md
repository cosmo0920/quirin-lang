# FQ-57: W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED

Card FQ-57, base `3c96189ec`, branch
`card/fq-57-w44-resource-view-refusal-unclassified`, implementation
`200f28fc2`. The follow-up came from
[W44-PROVIDER-RESOURCE-VIEW](../archive/waves-40-47/w44-provider-resource-view/README.md).
Triage: [FT-2](../ft-2-followup-triage/README.md), row 7.

## Increment

The increment paragraph is in
[integration-amendments.json](integration-amendments.json)
(`increment_paragraph`).

## 1. The defect

`providers/contracts.py sync` puts a module in its crate's resource view
exactly when the resource-contract loader accepts it alone. Before this card,
every other module was dropped from the view silently. The probe example
`provider_resource_views` already returned each module's refusal text
(`refused`), but `loader_resource_views` discarded it. So a module meant as a
resource contract but refused for a typo was left out at `sync` time, and
`check` then held the view without it. Its calls stay `Unknown`, which is
fail-closed for verdicts, but the defect stayed hidden.

Check before building: `git log --oneline 3c96189ec --grep
W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED` names only the W44 card that filed the
follow-up. The matrix entry was still open, and no code read `refused`. The
follow-up was open as triaged.

## 2. What changed

| File | Change |
|---|---|
| `providers/contracts.py` | `loader_resource_views` now keeps the probe's `refused` text. New `claims_resource_vocabulary`, `read_exclusions`, `classify_module`, `classify_view_refusals` and `views_with_classification`, which `maintain_load_path` uses in both `sync` (inside `write_manifest`'s `complete`, so a refusal writes nothing) and `check`. Module docstring extended. |
| `providers/resource-view-exclusions.json` | New reviewed record (`quirin-resource-view-exclusions/1`, canonical JSON): the 70 modules in no view at base, each with its vocabulary and a reading file. |
| `providers/tests/test_contract_load_path.py` | Four new tests and one updated test (below); the real-workspace test pins the classification counts. |
| `proof/QCore/ResourceViewClassification.lean`, `proof/AuditResourceViewClassification.lean`, `proof/QCore.lean` (generated) | Lean model, 13 audited theorems. |
| `docs/agents/providers.md` | "Refusal classification" paragraph after "Resource view". |

Nothing changed under `crates/*/src` or `compiler/src`. No contract text,
`contract-inventory.lock`, `contracts.lock`, `contract-load-path.json` or
`cycle19-resource-contracts.json` changed. `contracts.py check` exits 0 on
the committed tree.

### 2.1 The classification

Each owned module of a load-path crate that is in no view (resource, bounds
or outer) gets one class from three facts:

| In a view | Claims resource vocabulary | Recorded | Class |
|---|---|---|---|
| yes | any | yes | **refused**: stale exclusion |
| yes | any | no | view (unchanged) |
| no | yes | any | **refused**: malformed resource module |
| no | no | yes | excluded (another checker's vocabulary) |
| no | no | no | **refused**: unclassified |

A module *claims the resource vocabulary* when, with comments stripped, it
holds a `requires resource_contract_v1;` selector or a `contract inherit`.
Contract specification C04 makes the selector mandatory on every resource
declaration. An inheriting declaration elaborates its parent's resource
clauses (C15); `monkey/memory.qv` and `fluent_bit/resource_string.qv` are
resource-view modules with no selector of their own. The claim is read
lexically. It is a premise, and it is used only to refuse more. On the base
tree it holds for every resource-view module and for none of the 82 modules
the resource loader refuses.

The record is the out-of-band vocabulary marker the follow-up proposed. It
leaves contract text, and so every lock and digest, untouched. It is refused
when:

- it is not canonical;
- it names a crate not on the load path, or a module its crate does not own;
- a vocabulary is not one of the seven;
- a reader is empty;
- it records a module that a loader accepts.

Refusals are collected, so one run names every case. A misspelt selector
(`resource_contrct_v1`) claims nothing, so the module needs a record entry
and is refused as unclassified.

### 2.2 Census of today's refusals

At base `3c96189ec` the ten load-path crates own 248 modules. The views hold
166 resource, 10 bounds and 2 outer modules. The other 70 are each refused
by the resource loader, and none claims the resource vocabulary. There is
**no genuinely malformed module**, and no view moves. Per-module refusal
text and class: [census.json](census.json) (probe output SHA-256
`ee9c7c02d7c1e5e16f682412bdc5020d268ea1d1c872fb20d8557c67bb82dd79`, kept
privately).

| Vocabulary | Modules | Examples (reader) |
|---|---:|---|
| source-policy | 32 | `chunkio/file_close.qv` (quirin-source-analysis `chunkio/file_close.rs`), `monkey/wait_failure_policy.qv`, `fluent_bit/busy_state.qv`, `library/source_projection.qv` |
| observation | 18 | `chunkio/filesystem_*_observation.qv` (`scripts/cycle19_*_observations.py`), `monkey/descriptor_observation.qv`, `library/descriptor_native_observation.qv` |
| lifecycle | 10 | `chunkio/chunk_destructor.qv` (`qcore-contract` `contract_views.rs`), `librdkafka/queue_destructor.qv`, `cfl/lifetime/arena_lifetime.qv`, `library/custody_evidence.qv` |
| callee-effect | 5 | `libc/callee_effects.qv`, `libc/frame_effects.qv`, `libc/descriptor_close.qv`, `libc/zero_filled.qv`, `librdkafka/zero_filled.qv` |
| declared-model | 3 | `cfl/atomic.qv`, `cfl/hash_state.qv`, `cfl/intrusive_list.qv` (each says in a comment that it has no `resource_contract_v1` marker) |
| allocator-profile | 1 | `fluent_bit/memory.qv` (`ordinary_allocator_profile`) |
| language-corpus | 1 | `language/quantified_indices.qv` (`compiler/tests/quant_index_contracts.rs`) |

The W44 census counted 64 refused modules, then named `.qcore`. Since then,
`cmetrics/counter_reset` has left the load path (CMetrics is now a user
crate), and `cfl/arena_lifetime` has moved to `cfl/lifetime/arena_lifetime.qv`.
Later cards added seven modules for their own consumers: `cfl/atomic.qv`,
`cfl/hash_state.qv`, `librdkafka/zero_filled.qv` and the four libc effect,
close and zero-fill models. Four refused modules mention
`resource_contract_v1`: `chunkio/filesystem_outcomes.qv` and the three cfl
declared models. Each mentions it only in a comment, which the census
strips.

### 2.3 Demonstration on the real tree

[scripts/typo_demo.py](scripts/typo_demo.py) uses a temporary fixture and
commits nothing. It rewrites `providers/quirin-provider-msgpack/contracts/msgpack/sbuffer.qv`
(a resource-view module), runs `contracts.py check` and `sync`, restores the
bytes and asserts SHA-256 `fc6f69fc…`. It also checks that `git status` under
`providers/` is unchanged, then reruns `check`
([typo-demo.json](typo-demo.json), paths normalised):

| Case | `check` | `sync` | Other tree changes | Message |
|---|---:|---:|---|---|
| clause typo `resource_relased(sbuf, nullable)` | 1 | 1 | none | `claims the resource vocabulary but the resource loader refuses it (… unsupported predicate …): a malformed resource module is never left out of the view` |
| selector typo `resource_contrct_v1` | 1 | 1 | none | `is in no loader's view and is not recorded in resource-view-exclusions.json (… unsupported or duplicate requirement …)` |
| restored | 0 | — | — | — |

Before this card, the same `sync` would have exited 0 and dropped
`msgpack/sbuffer.qv` from `quirin-provider-msgpack`'s view (the W44 report's
mechanism).

## 3. Lean parity

`QCore.ResourceViewClassification` (13 theorems, all `[propext]` only, audited
by `AuditResourceViewClassification.lean`):

- `classify_table`: the eight rows of §2.1. Python's
  `test_classification_matches_the_lean_table` pins `classify_module` to the
  same rows. This decision table is the binding, maintained by review
  (constraint 28).
- `malformed_resource_refused`, `resource_claim_never_excluded`: a module out
  of every view that claims the resource vocabulary is refused, recorded or
  not, and never excluded.
- `unclassified_refused`: an unrecorded module out of every view is refused.
- `recorded_view_refused`: recording a module that a view holds is refused.
- `excluded_iff`, `view_iff`: exactly when each non-refusing class arises.
- `check_ok_iff`: the crate check passes only when no module refuses, and
  then it returns the views unchanged.
- `check_preserves_views`, `check_admits_nothing`: classification never adds
  a module to a view.
- `check_refuses_malformed`, `check_refuses_unclassified`: one such module
  anywhere fails the whole check.
- `check_ok_out_of_view_excluded`: every module out of every view that a
  passing check sees is recorded and claims no resource vocabulary.

## 4. Controls

In `providers/tests/test_contract_load_path.py`, on synthetic trees:

- `test_a_refused_module_is_classified_or_sync_and_check_fail`
  - Positive: a recorded policy module passes `sync` and `check`, and the
    views equal the stand-in loader's.
  - Negative cases, each refused by both `sync` and `check` with the manifest
    bytes unchanged:
    - the policy module unrecorded;
    - a new clause-typo module, recorded or not (the loader's refusal text is
      quoted);
    - a new selector-typo module;
    - an existing view module edited to a clause typo (here `check` names the
      malformed module itself);
    - an exclusion that a loader accepts;
    - an unowned module;
    - an unknown crate;
    - an unknown vocabulary;
    - a non-canonical record.
  - For a module new to the tree, `check` first refuses the manifest as stale,
    and `sync` names the defect.
- `test_classification_matches_the_lean_table`: the decision table.
- `test_resource_vocabulary_claim_is_read_outside_comments`: the selector, an
  inheriting child and a clause typo claim the vocabulary. A misspelt
  selector, the policy module and a selector inside `//` or `/* */` do not.
- `test_the_real_workspace_manifest_is_current` now also pins the real
  classification: 70 excluded, with the per-vocabulary counts of §2.2.
- `test_resource_views_are_generated_by_sync_and_checked` records its policy
  module.

## 5. What stays open

- `RESOURCE-VIEW-EXCLUSION-VOCABULARY-UNCHECKED` (registered): a recorded
  vocabulary and reader are a reviewed claim. contracts.py does not run that
  vocabulary's reader, so a defect inside a non-resource module (a misspelt
  observation predicate) is caught only by its consumer's own tests. This is
  fail-closed for resource verdicts.
- User load-path crates (`providers/user-crates-load-path.json`) are out of
  scope: their views come from `quirin-audit plugin sync`, and
  `maintain_user_load_path` already refuses a declaration that no checker
  binds.

## 6. Findings

- No malformed resource module exists at base. All 70 modules in no view are
  written for other checkers.
- The base probe's `refused` map named a module's loader refusal, but
  `providers/contracts.py` discarded it. It is now quoted in every refusal.

## 7. Files likely to conflict

- `providers/contracts.py`: new code before `view_difference`, and the two
  `maintain_load_path` call sites.
- `providers/tests/test_contract_load_path.py`: new helpers before `BOUNDS`,
  and tests before `test_bounds_views_are_generated_by_sync_and_checked`.
- `providers/resource-view-exclusions.json`: any card that adds a non-resource
  module to a load-path crate must now add an entry here, or `sync` refuses.
- `docs/agents/providers.md`, and the generated `proof/QCore.lean`.

## 8. Gate

Scoped gate: `sh …/private/toolchain/env.sh python3 scripts/gate_scope.py
--base 3c96189ec --out <worktree>/private/gate`. The record is
[gate.json](gate.json).

| Step | Exit | Result |
|---|---:|---|
| submodules, fmt, clippy | 0 | |
| provider fmt, clippy, package build, verify-all, verify | 0 | verify-all: 5 packages |
| python | 0 | 933 tests OK |
| lean (whole project, `check_lean_audits.py`) | 0 | 674 audits passed |
| rust-suite | not started | Queued in the audit queue for about an hour (07:27Z to 08:26Z) behind four jobs, with the head draining behind two long-held audit slots. Stopped by the card per the brief (gate_scope exit 143). |
| provider-test, reevaluation probes | not run | Scheduled after rust-suite. |

No Rust source changed. The Rust suite and the provider workspace `cargo
test` are left to the supervisor on the merged tip.

Targeted checks run before the gate:

| Command | Exit | Result | Log |
|---|---:|---|---|
| `python3 -m unittest providers.tests.test_contract_load_path` | 0 | 33 tests OK | console |
| `gate_slot.py build -- python3 providers/contracts.py check` (real tree) | 0 | | `private/fq57/check1.log` |
| `gate_slot.py lean -- python3 scripts/gate_lean.py --module QCore.ResourceViewClassification --audit AuditResourceViewClassification.lean` | 0 | 1 audit, 13 theorems, `[propext]` only | `private/fq57/lean2.log` |
| `gate_slot.py build -- python3 …/scripts/typo_demo.py` | 0 | §2.3 | `private/fq57/typo-demo2.log` |
| `python3 scripts/apply_amendments.py …/integration-amendments.json --check` | 0 | retire 1, register 1 | console |
