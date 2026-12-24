# PROVIDER-LOCAL-ROOT-IN-AUDITED-PROJECT: an audited project supplies no trusted contract unless named

Base `6cc887374`. Contracts are trusted input. This card stops an audit from
taking them, unasked, from the project it audits.

## The defect

With no bounds provider named, `array-bounds` read
`providers/quirin-bounds-provider-*` from the working directory first. Run
inside a project that ships such a crate, it used the project's own contract.
The new tests, run on the base, show `Safe` for
`n = own_len(31); buf[n] = 0;` with `char buf[32]`; it is now `Unknown`.

`quirin-audit contracts` had the same defect: its default load path is
`providers/contract-load-path.json` in the working directory, and its default
source root is that directory too.

## The rule

A default location is used only if it is outside the audited project, or is the
tool's own. Code: `crates/qcore-contract/src/audited_project.rs`.

**The tool's own** is `providers/` of the source tree the executable was built
from (its compile-time path, resolved, while that tree is still there). It is
used even for sources inside that tree, so the usual workflow and
quirin-lang's fixtures do not change.

**The audited project**, by command:

| Command | Project |
|---|---|
| `array-bounds` | see below, from every file of the compile database and every `--source-dir` |
| `pipeline`, `prepare --pipeline` | the same, from the files of the array-bounds stage |
| `current` | the same, from `--checkout`; the checkout itself is in the project, so its extent is always known |
| `contracts` | the same, from the source root and the named sources |
| `parallel-races` | not needed: it has no default local directory |

From each source, the project reaches up to the nearest directory with a `.git`
directory. A `.git` file (submodule, linked worktree) does not stop the search.
Build directories of the compile database belong to the project. A location is
refused when:

1. it is inside the project, by its resolved path or as spelled; or
2. the directory that holds it also holds an audited source; or
3. some source has no `.git` above it, so nothing shows where the project ends.

Case 3 is the fail-closed answer to "the command cannot know".

A refused bounds directory is skipped and the next default is tried, so the
tool's own contracts still load. The run prints the directory, the reason and
how to name it; a pipeline report lists it in `metrics.ignored_providers`, a key
that is present only then. `contracts` has no other default, so it stops.

## Naming

- A directory, or the name of a crate only the project has, is used.
- A name that the project's crate shares with another (the tool's, or a cached
  one) is refused with both paths. Before, the project's copy won.
- A bare name that is both a directory and a known crate is refused with both
  spellings. This covers `--bounds-provider`, `--parallel-provider`,
  `bounds_providers` and a manifest's `providers`. In a manifest, `libc` used to
  select a directory `libc/` beside the manifest over the built-in provider.
- A crate name cached from two registries is refused with both paths
  (PROVIDER-REGISTRY-NAME-IN-TWO-REGISTRIES). Cargo can keep two cache
  directories for crates.io itself; that is refused too.

## The user's workflow

Base and new binaries, run from this checkout, gave the same output and exit:

| Run | Result on both |
|---|---|
| `array-bounds`, 47 Fluent Bit units (`src/flb_u*`, `flb_s*`, `aws`, CFL) by compile database | 42 accesses: 38 Safe, 4 Unknown |
| the same with both bounds providers named | the same counts |
| `parallel-races` on those units | identical |
| `prepare --pipeline` on those units | identical but for elapsed times |
| `array-bounds --source-dir` on `lib/cfl/src` of a separate Fluent Bit checkout | 3 Safe |
| `array-bounds` on `compiler/tests/fixtures` | 13 Safe |

No full audit was run. `current` was tested on fixtures only.

## What does change for a legitimate user

These look the same as an untrusted project, so they are refused and the user
names the provider:

- A binary run from a checkout it was **not** built from, on sources that
  checkout holds: a copied or moved checkout, a downloaded binary, or the main
  checkout's binary run in a card worktree on that worktree's fixtures. If the
  build tree still exists, its `providers/` is used instead.
- A user's own `providers/` directly above the audited checkout.
- Sources with no `.git`, such as a release archive, with any `providers/` but
  the tool's own.

## Not covered

- A different project placed at the exact path the tool was built at, with a
  file `crates/qcore-contract/src/provider_location.rs`, is taken for the tool's
  tree. A path cannot tell them apart. This was so before.
- A source archive that ships a `.git` directory below its top can hide its
  extent, if the audit runs in a sibling subdirectory with a `providers/`. Git
  does not store such a directory, so a clone cannot.
- A bind mount or hard link of the project elsewhere is not recognised.
- A configuration, manifest or variable that names a provider counts as the
  user naming it, whoever wrote the file.

`prepare` (repository) and `pin` (load path) also default to the working
directory. `prepare` runs that repository's scripts, so its trust question is
wider than contracts. Registered as `PREPARE-PIN-DEFAULT-REPOSITORY-TRUST`, not
measured. The user crates' load path has no default in an audit command; `pin`
takes it from beside its load path. Profiles default to the build tree.

No Lean change: this decides which contract files are read, not a rule about C
or a verdict. No new static, thread-local or `QCORE_` variable.

## Tests

- `crates/qcore-audit/tests/local_provider_roots.rs` (new, 9): the project's own
  crate ignored, and used when named; a nested directory and a submodule; a
  workspace outside; links in both directions; the tool's own checkout; the
  refusals; the pipeline report; the load path. All 9 failed on the base; one of
  them, the own-checkout control, failed because its fixture path was wrong, so
  it is a control and not a reproduction.
- `audited_project.rs`: Windows drive, case, separator, `\\?\` and UNC forms as
  text, so they run on every host. They were not run on Windows.
- `array_bounds_contract.rs`: two registries. `current_cli.rs`: `current`.
- `no_build_cli.rs`: one existing test took the default load path from beside
  the tree it audited, the layout now refused. It now audits a tree elsewhere.

## Likely conflicts

`provider_location.rs` (`locate` returns a `Result`), `array_bounds_contract.rs`
(`bounds_provider_search` takes the audited project), `parallel_contract.rs`
(`load_parallel_providers_from`), `array_bounds_pass.rs`, `pipeline.rs`
(provider loading and the array-bounds `metrics`), `current_cli.rs`
(`anchor_provider`), `current_route.rs` (one argument), `no_build.rs` (default
load path), `scripts/gate_scope_walkers.json`, `providers/README.md`.

## Gate

See [gate.md](gate.md).
