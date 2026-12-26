# PREPARE-PIN-DEFAULT-REPOSITORY-TRUST: no repository from an unrelated working directory

Base `8d1b6b17a`. `quirin-audit` reads contracts from a quirin-lang repository
and runs its scripts. This card stops it from taking an audited project for
that repository because the command was started there.

## The defect, measured

`crates/qcore-audit/tests/default_repository.rs` builds a harmless project with
the repository's layout. Its `providers/package.py` only writes a marker file.
On the base, `quirin-audit prepare --fluent-bit . --run --fb-core`, run inside
it, wrote the marker: the project's script ran. `pin --verify-contracts` read the
project's load path. Both now stop before that, and the marker is not written.

## The rule

A command given no repository accepts the working directory only if it is

- the source tree the executable was built from, or
- another worktree, main or linked, of that tree's Git repository.

Anything else is refused with a message that names the option to use. If the
source tree is gone (an installed binary), every default is refused.

The tool's repository decides what its worktrees are: its
`.git/worktrees/*/gitdir` must name the directory, and the directory's `.git`
file must name that entry. A `.git` file or link in a project is not enough.

This is stricter than the follow-up's `AuditedProject::supplies`. That test
needs an audited project, which `pin --verify-contracts`, `pin --window-*` and
`prepare` without `--fluent-bit` do not name. It would also accept an imitation
beside the project named by `--fluent-bit`, and these commands run code.

Code: `crates/quirin-audit-plugin/src/tool_checkout.rs`. It is in the plugin SDK
because `quirin-audit` and the plugins both link that crate. Paths are compared
after `canonicalize`, which gives one spelling for links, Windows letter case,
separators and the `\\?\` prefix.

## Commands that default to the working directory

| Command | What it took from there | Now |
|---|---|---|
| `prepare`, `prepare clang-build`, `prepare monkey` | profiles, load path; ran `providers/package.py` | refused; `--repository DIR` |
| `pin`, every form without `--modules` | load path, locks, lock-set window (read and written) | refused; `--load-path FILE` |
| `repin` | the same, and the user load path beside it | refused; `--load-path FILE` |
| `views` | `contract/corpus.json`, `providers/contract-views.lock` (written) | refused; `--corpus FILE` and `--lock FILE` |
| `libevent prepare` (plugin) | profile; ran CMake on `third_party/libevent` | refused; `--repository DIR` |
| `libcurl install` (plugin) | the load path the user crate extends | refused; `--repository DIR` |
| `measure` (plugin) | revisions and inputs; ran `scripts/gate_slot.py` and `scripts/evaluation_profiles.py` | refused; `--repository DIR` |
| `contracts`, `array-bounds`, `current`, pipelines | default contracts | not changed: covered by PROVIDER-LOCAL-ROOT-IN-AUDITED-PROJECT |

Not repository defaults, so not changed: `pinned` takes the audited checkout from
`../fluent-bit`; `plugin signing-payload` and `plugin admission` read the settings
file the user names. The Python tools use the location of their own file.

## Runs by hand

Binary built in a scratch clone, which has a linked worktree:

| Working directory | `pin --window-check` | `prepare monkey` |
|---|---|---|
| the clone; its linked worktree | exit 0 | repository accepted |
| another clone of quirin-lang | refused | not run |
| either, after the clone was moved away | refused, "which is gone" | refused, "which is gone" |
| the moved clone, with the option | exit 0 | repository accepted |

`views --check` and `pin --verify-contracts` also exit 0 in the first row. The
binary of this card's linked worktree works in the primary checkout.

`prepare --fluent-bit <checkout>` at Fluent Bit `e7117a6d3`, without
`--repository`, run from the tool's tree by the base and the new binary into the
same output path: both exit 0, equal standard output, and the six JSON records
compared (`prepare.json`, both compile databases, the provenance and Monkey
records, CMake's install list) are byte-identical. `--run` was not used.

## What changes for a legitimate user

- A binary built in another clone, a downloaded one, or one whose tree is gone
  needs the option, even inside a real quirin-lang checkout.
- `measure` over recorded runs from a scratch directory needs `--repository`.
  Its own tests did this and now name one.

## Not covered

- A foreign branch checked out in a worktree of the tool's repository is the
  tool's repository.
- A tree placed later at the exact path the tool was built at, with a file
  `crates/quirin-audit-plugin/src/tool_checkout.rs`, is taken for the tool's.
- A repository, load path or configuration the user names is trusted.
- The Windows path test is compiled and linted for Windows, but was not run
  there.

No Lean change: this decides which files are read, not a rule about C or a
verdict. No verdict lock moved. No new static, thread-local or `QCORE_` variable.

## Tests

- `default_repository.rs` (new, 4): `prepare`; `pin`, `repin` and `views`; a named
  repository, whose script does run; the tool's own tree. The first two failed on
  the base.
- `tool_checkout.rs` (4 on Linux, 1 on Windows only): worktrees in both
  directions and with relative links, false `.git` files, a stale entry, a source
  tree that is gone, symbolic links.
- One control in each of the `libevent`, `libcurl` and `measure` plugins.

## Likely conflicts

`prepare.rs` (`repository_root`), `contract_pin.rs` (default load path),
`views.rs`, the three plugins' repository default,
`scripts/gate_scope_walkers.json`, `providers/README.md`.

## Gate

See [gate.md](gate.md).
