# AUDIT-WALL-TIME-MEASURE: where `prepare --run` spends its time

Base `95fca963b` (r125). Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e`
(the revision main's contracts are pinned to, commit `0259b3bb8`), cloned
read-only from the local checkout. User decision 2026-12-04: "launch the
measurement card with the -j2 change".

## Probe (base, before any change)

**The `-j2` sites.** `crates/qcore-audit/src/prepare.rs` runs two
`cmake --build` steps, both with a literal `-j2`: `cmetrics-static`
(`native_build_command`) and the generated-inputs targets
(`generated_inputs_build_command`). Monkey is configured only; `prepare`
builds nothing for it. `--build-jobs N` was accepted only with `--link`
(link build and object reproduction, default 2). The libevent external
subcommand (`crates/quirin-audit-plugin-libevent`, `event_core_static -j2`) is
a different command and outside this card.

**Base prepare, timed** (`scripts/prepare.sh base base`, a `short` slot, every
stderr line timestamped by `scripts/timed.py`; host idle, 32 CPUs):

| Stage | Seconds |
|---|---:|
| clone (`git clone --no-hardlinks --no-checkout` + checkout) | 0.8 |
| Fluent Bit CMake configure | 19.1 |
| `cmetrics-static` build, `-j2` | 1.1 |
| generated-inputs build, `-j2` | 8.6 |
| Monkey configure | 14.5 |
| **total** | **44.8** |

Peak RSS 172 MiB; user 30.9 s, system 18.5 s. The two `-j2` builds are 9.7 s
of 44.8 s; the two configures, which no `-j` reaches, are 33.6 s.

**The unit-timing hook.** The `unit-timing` feature's only call sites are in
`pinned_route.rs` and `pinned_route/checkpoints.rs`; `quirin-audit current`
does not reach it. The current route's non-checkpoint path already wraps each
unit in `route_progress::Phase::unit`, which, with `QCORE_AUDIT_PROGRESS=1`,
writes `progress: [Ns] <phase>: done k/n <unit> in X.Xs` to standard error
(nothing else reads the variable; the invocation record does not list it).
That gives per-unit wall times for the shipped binary with no code change,
so this card uses it rather than extending the compiled-out feature.
