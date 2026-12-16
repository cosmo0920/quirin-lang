# FQ-59: PROOF-GATED-LIVENESS-CHECK-FILE-SCOPED

Card **FQ-59**, follow-up `PROOF-GATED-LIVENESS-CHECK-FILE-SCOPED` (recorded
by STABILITY-REEVAL-4; triage FT-1, effort S, tooling). Base `3c96189ec`,
branch `card/fq-59-proof-gated-liveness-check-file-scoped`. Commits:
implementation `4fa785e36`, records (this report).

## Increment paragraph

See `increment_paragraph` in
[integration-amendments.json](integration-amendments.json).

## The gaps and the fix

The follow-up was still open at the base. `git log --grep` names only its
registering commit `dd95f7d14`, and the check at
`compiler/tests/ct_corpus.rs` (`proof_gated_cases_name_a_live_test_that_reads_the_cases_own_fixture`)
still had both gaps:

- **(a) file scope.** The check asserted `text.contains(include_str!("fixtures/ct/<ID>/case.qr"))`
  on the whole file. So the fixture read of a sibling test, or a mention in a
  comment, satisfied it for a named test that reads nothing. This matters
  because 36 of the 50 proof-gated cases share a file with other legs
  (`ct_task_refusal_proof_legs.rs`, `ct_mutex_guard_proof_leg.rs`,
  `ctp4_proof_legs.rs` and others).
- **(b) cfg.** The attribute scan refused only `ignore`. A `#[cfg(...)]` on
  the leg would leave the proof numerator counting a stage that is compiled
  out on some host, or on every host. A multi-line attribute also ended the
  scan early. The signature was found with `text.find`, so a doc-comment
  mention of `fn <test>()` placed earlier in the file would have been read as
  the definition.

The check now delegates to `proof_leg_liveness_refusal(test, text, fixture,
host_gate)`. It returns `None` for a live leg, and the refusal reason
otherwise. It parses lexically, and a shape it cannot read is refused:

1. Comments and the whole of every string, raw-string, byte-string and char
   literal are masked byte for byte before any structure is read. A name
   inside a comment or string therefore never counts as code.
2. A `#![cfg(...)]` or `#![cfg_attr(...)]` on the file is refused.
3. The named test must be defined exactly once, as a top-level
   `fn <test>()` (module path empty, brace depth 0). A test nested in a
   `mod` could be compiled out by the module's attributes.
4. The outer attributes above the test are read by bracket matching, so
   multi-line attributes are handled. The block must contain `#[test]` and no
   `ignore`. `#[cfg_attr(...)]` is refused. `#[cfg(...)]` is refused unless it
   is exactly `target_os = "x"` or `any(target_os = …)`, and that set equals
   the case's recorded proof-stage `host_gate` in `docs/reevaluation/ct_manifest.json`.
   That field is the only host scoping this harness already accepts for an
   executed stage. The proof plan records it for no case today
   (`StagePlan::executed(executor, 1, None)`, and the manifest check pins it to
   that), so every proof-leg `cfg` is refused until a case states its host
   scope there.
5. A `cfg` or `cfg_attr` anywhere in the test's own body is refused. This
   covers `if cfg!(…) { return; }` and statement-level `#[cfg]` on the call.
6. **Reachability.** Starting from the test's own body, the check follows
   every word that resolves to exactly one item of the file. An unqualified
   name resolves in the word's own module; a path resolves through
   `self`/`super`/`crate`/child modules. Imports and methods (`.name`) are
   never followed. A `const` or `static` contributes its initializer; a
   function contributes its body, but only when it is called (`name(`). The
   leg passes only if the literal `include_str!("fixtures/ct/<ID>/case.<ext>")`
   occurs in code within what it reaches. This resolves the `CTP-4` shape:
   eight modules each define their own `run`, and the test calls `ct06::run()`.

## What changed, file by file

- `compiler/tests/ct_corpus.rs`:
  - the liveness test now calls `proof_leg_liveness_refusal` and reads the
    case's proof `host_gate` from the manifest;
  - new helpers: `proof_leg_liveness_refusal`, `mask_rust_comments_and_literals`,
    `raw_string_prefix`, `identifiers`/`Word`, `module_blocks`,
    `enclosing_module`, `item_definitions`, `resolve_word`,
    `attributes_before`, `target_os_scope`, plus small byte utilities;
  - new self-test `proof_leg_liveness_check_admits_and_refuses_the_named_shapes`.

  This is test code only. Nothing under `crates/*/src` or `compiler/src`
  changes.
- `docs/reports/fq-59-proof-gated-liveness-check-file-scoped/`: this
  report, `integration-amendments.json`, `mutation_controls.py` (the harness)
  and `mutation-logs/` (per-mutation logs, with `Compiling` lines stripped).

There is no semantic change to the checker, the language or any verdict, so
no Lean module or theorem is added (hard invariant 6 binds semantic changes).

## Controls

**Synthetic self-test** (`proof_leg_liveness_check_admits_and_refuses_the_named_shapes`).

It admits 6 shapes:
- a `const` read;
- a two-level helper chain;
- a literal in the body;
- the `CTP-4` module/`run` shape;
- multi-line attributes;
- a `target_os` scope equal to a recorded gate.

It refuses 21 shapes:
- a sibling test's read;
- a comment or string mention;
- a method of the same name;
- the `CTP-4` shape calling another case's module;
- a same-named helper in another module;
- a function named but not called;
- `cfg!` in the body;
- statement-level `#[cfg]` in the body;
- `#[cfg(any())]`;
- `#[cfg(target_os = "linux")]` with no gate;
- the same with a different gate;
- `#[cfg(feature = …)]` with a gate;
- `#[cfg_attr(windows, ignore)]`;
- `#[cfg_attr(unix, test)]`;
- `#![cfg]` on the file;
- a missing test;
- a test mentioned only in a doc comment;
- a non-`#[test]` function;
- `#[ignore = …]`;
- a test nested in a `mod`;
- a doubly defined test.

**Real-file mutations** (`mutation_controls.py`, run through a
`gate_slot.py build` lane). Each mutation rewrites
`compiler/tests/ct07_proof_leg.rs`, runs the liveness test with `--exact`,
then restores the bytes and asserts the round trip. None is committed.

| Mutation of CT07's leg | Gap | Result | Old check |
|---|---|---|---|
| `artifact_of("case.qr", CT07_SOURCE)` → `include_str!("fixtures/ct/CT01/case.qr")`; `CT07_SOURCE` stays defined and used by the sibling mutation tests | (a) | exit 101, "does not reach `include_str!(\"fixtures/ct/CT07/case.qr\")`" | green: the file still contains the literal (line 85) |
| `#[cfg(any())]` under `#[test]` | (b) | exit 101, "carries `#[cfg(any())]`" | green: no `ignore` in the block |
| `#[cfg(target_os = "linux")]` above `#[test]` | (b) | exit 101, "carries `#[cfg(target_os=\"linux\")]`" | green: no `ignore` in the block |
| baseline after restore | — | exit 0 | — |

The "Old check" column is read from the base code, not run.

**Measured once on this host** (commit `4fa785e36`). The harness and the
four logs are in this directory.

With the new check, all 50 `PROOF_GATED_CASES` pass, CT07 included. That run
used `cargo test -p qcore-compiler --test ct_corpus proof_` and reported
2 passed.

## Verdict movement

None. No lock, pinned expectation, manifest row or stage moves. The proof
numerator is unchanged.

## What stays open

`PROOF-LEG-LIVENESS-HELPER-CFG` (registered). The `cfg` refusal reads only
the attribute block, the file's inner attributes and the test's own body. It
does not read the bodies of the helpers or `run` functions the body reaches.
In the `CTP-4` shape that is where all the work is, so `#[cfg]` or `cfg!`
inside `ctNN::run` would not be seen.

Reachability is also lexical. A call that sits after an early return, or in
dead code, still counts as reaching the fixture. Closing this needs a rule
for which `cfg` uses in helpers are host-neutral; `cfg!(windows)` CRLF
normalisation, for example, is legitimate. That is a decision the brief did
not take.

## Findings

- The 50 proof legs are spread over 20 files: 36 of the cases share a file
  with at least one other leg, and only 14 have a file of their own. So
  gap (a) was reachable for most of the numerator, not only for CT07.
- No current leg carries any `cfg`, inner `cfg` or ambiguity the new check
  refuses. Tightening it moved nothing.

## Files likely to conflict

- `compiler/tests/ct_corpus.rs`, in the region after
  `ct37_retains_sequential_transferred_payload_control`. Any card editing
  this check or adding tests next to it will conflict here.
- FQ-50 (`card/fq-50-ct07-f02-premise-pin-is-error-blind`) edits
  `compiler/tests/ct07_proof_leg.rs`. This card does not edit that file; it
  only mutates it temporarily. FQ-50's change keeps the `CT07_SOURCE` const
  and the `#[test]` signature, so the check should still pass after merging,
  but that is not verified here.

## Gate

| Command | Exit | Notes |
|---|---|---|
| `gate_slot.py build -- cargo test … --test ct_corpus proof_` | 0 | 2 passed |
| `gate_slot.py build -- python3 …/mutation_controls.py --log-dir private/fq59-mutations` | 0 | 3 red as expected, baseline 0 |
| `cargo fmt --all -- --check` | 0 | |
| `gate_slot.py build -- cargo clippy -p qcore-compiler --all-targets -- -D warnings` | 0 | |
| `CARGO_TARGET_DIR=private/win-target gate_slot.py build -- cargo clippy -p qcore-compiler --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings` | 0 | Windows target |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 673 audits passed (proof/ unchanged) |
| `gate_scope.py --base 3c96189ec --out private/gate` (scoped, on `21d376714`) | stopped | Steps that ran: submodules 0, fmt 0, clippy-qcore-audit 0, clippy-qcore-compiler 0, python 0 (933 tests OK). The rust-suite step (targets `qcore-audit::test::rule_switch_entry_points`, `qcore-compiler::test::ct_corpus`, `qcore-compiler::test::proof_leg_digests`) waited about 60 minutes in the shared audit queue without starting, so the card stopped it as its brief directs. |
| `gate_slot.py build -- cargo test … -p qcore-compiler --test ct_corpus --test proof_leg_digests` | 0 | Same targets run directly: 9 + 3 passed |
| `gate_slot.py build -- cargo test … -p qcore-audit --test rule_switch_entry_points` | 0 | 4 passed |

The supervisor runs the Rust suite on the merged tip.
