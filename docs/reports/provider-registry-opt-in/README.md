# PROVIDER-REGISTRY-OPT-IN: a cached contract crate is used only when named

Base `f569fb9c4`. Contracts are trusted input. This card stops the
`array-bounds` audit from taking them from crates the user never chose.

## The defect

With no `--bounds-provider`, no `QUIRIN_BOUNDS_PROVIDERS` and no local
`providers/` directory, `discover_default_bounds_provider_dirs` (`4c460922d`)
returned every `quirin-bounds-provider-*` crate in `$CARGO_HOME/registry/src`.
Anyone can publish that prefix.

Reproduced with the base binary, built in an exported tree whose local bounds
providers were removed, on `n = cached_len(31); buf[n] = 0;` with `char buf[32]`:

| `CARGO_HOME` holds | Base | This card |
|---|---|---|
| nothing | `Unknown` | `Unknown` |
| `quirin-bounds-provider-cached-1.2.3`, not named | **`Safe`**, silently | `Unknown`, and says no provider was loaded |
| the same, `--bounds-provider cached` | error (directories only) | `Safe`, origin `registry` printed |

`parallel_contract.rs` called the same helper only for a selector the user gave
that is not built in, and kept only the crate of that exact name. With none
named it uses the built-in contracts. So that path was already opt-in; a test
now holds it.

## The interface

`--bounds-provider` takes `NAME_OR_DIR`, like `--parallel-provider`. No new
option is needed, existing directory arguments keep their meaning, and both
passes share one lookup. A separate "allow the registry" switch was rejected:
it would admit every crate with the prefix again.

| How a provider is found | Before | After |
|---|---|---|
| `--bounds-provider DIR`, `bounds_providers`, manifest `providers` | loaded; missing is an error | the same |
| the same with a crate name | error | environment directories, local, then registry; missing is an error |
| `QUIRIN_BOUNDS_PROVIDERS`, all entries exist | loaded | the same |
| `QUIRIN_BOUNDS_PROVIDERS`, an entry is missing | skipped; with none left, the defaults | error, or looked up when it is a crate name |
| local `providers/` (working directory, executable's ancestors, source tree) | first that has one | the same |
| registry cache, nobody named the crate | **loaded** | not read |
| parallel: built-in, directory, environment, registry by name | loaded | the same |

A registry crate must match the name exactly and be a release
(`MAJOR.MINOR.PATCH`, optional build metadata); the newest is taken. A
pre-release is named by its directory, as before for parallel providers.

## What changed

- `crates/qcore-contract/src/provider_location.rs` (new): `ProviderSearch`,
  `LocatedProvider`, `ProviderOrigin`. It replaces the cache scan by prefix.
- `array_bounds_contract.rs`: `load_bounds_providers(named, search)` replaces
  `discover_default_bounds_provider_dirs` and `load_default_bounds_providers`.
- `parallel_contract.rs`: `load_parallel_providers_from` also returns the
  providers used. `load_parallel_providers` keeps its signature.
- `crates/qcore-audit`: `array-bounds`, `parallel-races`, `current` and
  `pipeline` print each provider's path, version and origin, or that there is
  none. A pipeline report adds `metrics.providers` per stage. `current` and its
  configuration keep a crate name as a name instead of making it a path.
- `providers/README.md` documents the lookup; usage texts are updated.
- `scripts/gate_scope_walkers.json`: the entry for the local listing follows it.

No Lean module changes: this decides which contract files are read, not a rule
about C or a verdict. An absent contract was already `Unknown`.

## Tests

All use a temporary `CARGO_HOME` or an explicit search, never the process's.

- `array_bounds_contract`: `the_registry_cache_is_read_only_for_a_named_provider`
  (unnamed, both spellings, environment, missing, no contract, local first, a
  longer crate name that is not a version of the shorter).
- `parallel_contract`: `a_cached_parallel_provider_is_loaded_only_by_name`.
- `provider_location`: Windows and Unix paths are not crate names; release order.
- `tests/named_contract_providers.rs`: child processes for `array-bounds` and
  `prepare --pipeline`.
- `tests/current_cli.rs`, `current_cli.rs`: `current` by command line and
  configuration.

## Default locations an audited project can supply

Measured with this card's binary: run inside a project that has
`providers/quirin-bounds-provider-own/`, the audit loads it and the access above
is `Safe`. The new line shows `origin: local`, but nothing refuses it.

- **Working directory's `providers/`**: yes, whenever the audit runs in the
  audited checkout. This is the main one.
- **Executable's ancestors (four levels)**: only if the binary is installed
  inside the audited project.
- **`CARGO_MANIFEST_DIR`**: no, unless the project can write to the source tree
  the tool was built from.
- **A name that is also a directory**: `--bounds-provider libfoo` run in a
  project that has `libfoo/` loads that directory, not the crate. The same holds
  for a parallel name that is not built in.

Recommendation: ignore a default local root that lies inside an audited source
root unless the user names it, and refuse a bare name that is also a directory
when a crate of that name exists. Registered as
`PROVIDER-LOCAL-ROOT-IN-AUDITED-PROJECT`; not changed here, because the user's
workflow uses these locations.

Also registered: `PROVIDER-REGISTRY-NAME-IN-TWO-REGISTRIES`. Two registries can
hold the same crate name, and the newest release wins whichever it came from.
The printed path shows which.

## Likely conflicts

`d8f64a1db`, the one newer commit on main when this card started, touches only
`crates/qcore-c-gateway/src/array_bounds.rs` and does not overlap. Later commits
may meet this card in `array_bounds_contract.rs` (discovery functions removed),
`parallel_contract.rs` (`load_parallel_providers`), `array_bounds_pass.rs`,
`parallel_race_pass.rs`, `pipeline.rs` and `current_route.rs` (provider loading).

## Gate

See [gate.md](gate.md).
