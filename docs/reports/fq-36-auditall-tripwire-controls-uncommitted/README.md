# FQ-36: AuditAll's tripwires carry committed controls

Base `004c14071` · Branch `card/fq-36-auditall-tripwire-controls-uncommitted` ·
Follow-up `AUDITALL-TRIPWIRE-CONTROLS-UNCOMMITTED` (retired) · Source
[STABILITY-REEVAL-1](../archive/language-and-tooling/stability-reeval-1/README.md) ·
Triage [FT-1](../ft-1-followup-triage/README.md)

## Increment paragraph

**FQ-36 (2026-12-15).** `proof/AuditAll.lean`'s two empty-count tripwires
(`statements == 0`, `checked == 0`) and the warning escalation the Lean gate
relies on now carry committed controls, replacing the wave-33 manual
injections. The whole-project audit is one scoped function,
`auditDeclarations`, which the audit runs over the `QCore.` /
`_private.QCore.` scopes as before; a `run_meta` control runs it over scopes
that select nothing and over one known theorem and requires each tripwire's
exact message (and a pass on the one-theorem scope), and a `run_cmd` control
refuses an audit run without `warningAsError` and checks that a probe warning
is escalated to an error and then discarded. `scripts/tests/test_check_lean_audits.py`
guards the controls' presence and `proof/lakefile.toml`'s
`warningAsError = true`. Measured in temporary copies only: removing either
tripwire, running without `-DwarningAsError=true`, or logging the probe as
information fails the audit; the reported counts (29,563 public theorems,
149,129 declarations) equal the base's. No verdict, Lean declaration or audit
count moved.

## Check before building

`git log --oneline 004c14071 --grep AUDITALL-TRIPWIRE-CONTROLS-UNCOMMITTED` is
empty. At the base the tripwires sat inline in AuditAll's final `run_elab`
and no file under `scripts/tests` or `proof/` exercised them; the only
committed control was the statement detector's four-case `run_elab`. The
follow-up was open as FT-1 stated.

## What changed

- `scripts/gen_lean_roots.py` (`AUDIT_ALL_BODY`) and the regenerated
  `proof/AuditAll.lean`:
  - `auditDeclarations (axiomScope statementScope : Name → Bool) : MetaM (Nat × Nat)`
    holds the unchanged axiom-closure check, statement check and both
    tripwires (same messages, same order), and returns the two counts.
  - `auditFailure?` returns the audit's error message or `none`.
  - Tripwire control (`run_meta`), with `empty := fun _ => false` and
    `one := (· == ``Nat.add_zero)`:

    | axiom scope | statement scope | required outcome |
    |---|---|---|
    | `empty` | `one` | `QCore axiom audit checked no declarations` |
    | `one` | `empty` | `QCore statement audit checked no theorems` |
    | `empty` | `empty` | `QCore statement audit checked no theorems` |
    | `one` | `one` | pass |

  - Warning control (`run_cmd`): fails unless `warningAsError` is set in the
    audit's options; logs a probe warning, requires the message log to hold
    an error, and restores the log, so a passing audit prints nothing new.
  - The audit itself: `auditDeclarations` over the base's scopes, then the
    two `logInfo` lines with unchanged text.
- `scripts/tests/test_check_lean_audits.py`: `AuditTripwireControlTests` (5
  tests): the QCore `lean_lib` keeps `leanOptions.warningAsError = true` and
  stays the default target (read with `tomllib`); every audit command carries
  `-DwarningAsError=true`; each tripwire message is both raised and required
  by a control case, with the passing case present; the reported counts come
  from an `auditDeclarations` call over both QCore scopes, reported once; the
  warning probe and its checks are present. The Lean controls fail the audit
  if a tripwire stops firing; these tests fail if the controls themselves are
  deleted.

No change under `crates/*/src`, `compiler/src`, `proof/QCore/` or any contract.

## Theorems

None added: the controls are elaborated checks, as the statement detector's
are, and the new definitions are private to `AuditAll.lean` (outside the
audited `QCore.` namespace), so the axiom and statement counts are unchanged.
No `sorry`, `admit` or axiom.

## Negative controls (temporary copies only)

Each mutant was a copy of the tip's `AuditAll.lean` in the session scratch
directory, run from `proof/` with `lake env lean` against the tip's build;
nothing was injected into the tree.

| Copy | Command flag | Exit | First error |
|---|---|---|---|
| base `AuditAll.lean` (`git show 004c14071:`) | `-DwarningAsError=true` | 0 | (counts 29,563 / 149,129) |
| tip | `-DwarningAsError=true` | 0 | (counts 29,563 / 149,129) |
| tip without the `statements == 0` tripwire | `-DwarningAsError=true` | 1 | `audit tripwire regression: expected some (QCore statement audit checked no theorems), got none` |
| tip without the `checked == 0` tripwire | `-DwarningAsError=true` | 1 | `audit tripwire regression: expected some (QCore axiom audit checked no declarations), got none` |
| tip | none | 1 | `audit run without warningAsError; ...` |
| tip with the probe as `logInfo` | `-DwarningAsError=true` | 1 | `warningAsError control: a warning was not escalated to an error` |

The lakefile option cannot be exercised from `AuditAll.lean` (the audit is not
a library module), so it is guarded statically above and was measured once in
a scratch Lake project with the same `[[lean_lib]]` stanza and a module using
a `@[deprecated]` theorem: `lake build` exit 1 (`` `old_probe` has been
deprecated``) with `leanOptions = { warningAsError = true }`, exit 0 with a
warning without it, under the pinned Lean 4.35.0.

## Verdict movement

None. The change touches only the Lean audit root, its generator and a Python
test; no verdict lock, vector, Lean declaration or audit count can move. The
audit's reported counts were compared with the base's directly (table above).

## What stays open

- `AUDITALL-FORBIDDEN-AXIOM-CONTROL` (registered): the audit's third failure
  path, `depends on forbidden axiom`, still has no committed control. Outside
  this follow-up's named tripwires; it needs a probe axiom added under
  `withoutModifyingEnv`, which deserves its own check against the project's
  axiom greps.

## Findings

- A refactor that bypassed `auditDeclarations` entirely would leave the Lean
  controls green; the Python test that the reported counts come from an
  `auditDeclarations` call over both QCore scopes covers that case textually.

## Files likely to conflict

`scripts/gen_lean_roots.py` and `proof/AuditAll.lean` (any card editing the
audit body; `proof/QCore.lean` is unaffected), `scripts/tests/test_check_lean_audits.py`
(additive class at the end).

## Gate

Logs under the worktree's `private/gate/` and `private/gate-card/`.

| Command | Exit | Result |
|---|---|---|
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | build 751 jobs, **663** Lean audits passed |
| `python3 -m unittest scripts.tests.test_check_lean_audits scripts.tests.test_generated_roots` | 0 | 51 tests |
| `gate_scope.py --base 004c14071 --out private/gate-card` (scoped, on `0533ebaa1`) | 143 (stopped by the card) | `submodules` ok; `fmt` exit 0; `clippy-qcore-compiler` exit 0; `clippy-quirin-audit-plugin-measure` exit 0; `lean` exit 0, **663** audits; `python` exit 0, **938** tests OK |
| `rust-suite` (9 test targets: `qcore-compiler` `float_ieee_vectors`, `proof_leg_digests`; 7 `quirin-audit-plugin-measure` targets) | not run | queued about an hour behind another card's pinned corpus audit holding `audit/0`; stopped per the card brief, left to the supervisor's run on the merged tip |

The rust-suite targets are planned only because they walk `proof/**` or
`scripts/**`; `proof_leg_digests` reads `proof/QCore/` only, which this card
does not touch. No change under `crates/` or `compiler/`, so Windows-target
Clippy and the LLP64 scan have nothing to check.
