# MEMORY-MODEL-COMPAT-LAYER prediction

Committed after the probe and before the change. Base for the gate and the
measurement: main `e578b8b21` (r107).

**The probe.** The three Windows CI failure groups were reproduced on this
Linux host, at base, without changing code:

- **Group 1.** The batched runner (`--batch-size`, which only Windows CI
  uses) over `qcore-e2e-contracts` and one tested crate exits 101 with CI's
  error: `built a unit no test target names:
  qcore-e2e-contracts::lib::qcore_e2e_contracts`. The crate already has
  `test = false`. The cause is that the runner's batch passes `--lib`
  explicitly, and cargo builds and runs an explicitly selected library even
  under `test = false`.
- **Groups 2 and 3.** The gateway's Clang is pointed at a wrapper that adds
  `--target=x86_64-pc-windows-msvc`, which simulates Windows CI's default
  target through `QCORE_CLANG`.
  - Group 3: the three `cross_unit_elements_released` tests fail with lines
    16 to 19 instead of 21 to 24, exactly as on CI. The cause is not a cfg
    branch in the fixture. Clang's own `<stddef.h>` is target-branched:
    `max_align_t` is 6 preprocessed lines on LP64 Linux and 1 under the MSVC
    target. The analysis numbers the lines of the plain preprocessed text, so
    every later line moves up by 5.
  - Group 2: the 7 CI tests fail with `unresolved scalar result typedef`.
    The cause is not a glibc typedef chain, because the prelude spells
    `size_t` as `__SIZE_TYPE__`. Under the MSVC target, Clang declares an
    implicit builtin `size_t` typedef beside the fixture's, so route T's
    result-typedef lookup finds two `TypedefDecl`s and refuses (fail-closed).

**What changes.** Only tests, the test runner, the LLP64 fixture scan and
records change; no `src/` file of any crate and no provider. The pinned
`046accf6` fixtures are read under their recorded target
(`tests/fixtures/fb_046accf6/TARGET`, `x86_64-pc-linux-gnu`). The shared
fragment `tests/support/memory_model.rs` emits the model-dependent typedefs
and `offsetof` with a fixed line count. The cross-unit tests compute their
expected lines from a marker. The runner expects the library units that its
explicit `--lib` builds.

**Can a verdict route move? No.** No production code changes, so the
release `quirin-audit` is built from the same sources at base and at the tip.

```measure-prediction
route corpus
none
route system
none
route slice
none
```
