# Isolation for admitted checker packages

Base `9b36d51bb`. The [host profile](../../../crates/qcore-verifier-host/src/admitted_isolation.rs)
is selected by `ProcessProvider::with_admitted_isolation()` on a verified
package. Selection is permanent for that provider. Supplying a custom
confinement policy in either order refuses execution. The integrating caller
must select it for every admitted checker. The default for other callers
remains `unenforced-legacy`.

## Enforcement

The host supports `linux-admitted-v1` on native Linux x86-64. Unsupported
targets, unavailable mechanisms, excess limits, invalid packages and failed
setup refuse execution. The registry returns Unknown on host failure.
`last_execution()` records no enforced plan when spawning fails.

- A dedicated immutable package can contain up to 1,024 entries. Only its
  regular files are readable. Only its verified entrypoint gets execution
  permission. Links and special files are refused. The host adds the system
  loader, x86-64 runtime libraries, shell and loader cache, with
  `/dev/null` the sole writable path. The profile requires
  [Landlock ABI 3](https://docs.kernel.org/userspace-api/landlock.html)
  or later to mediate truncation as well as reads and writes.
- Before exec, the child sets no-new-privileges and restricts its filesystem.
  The [close_range](https://man7.org/linux/man-pages/man2/close_range.2.html)
  close-on-exec flag covers every descriptor above the three protocol pipes,
  preserving the spawn error channel until exec. The
  [seccomp](https://docs.kernel.org/userspace-api/seccomp_filter.html)
  filter checks the architecture and allows only named native system calls.
  The [x32 bit](https://man7.org/linux/man-pages/man2/seccomp.2.html) is part
  of the comparison. Socket creation, process creation, signal delivery to
  other processes, tracing and IPC calls have no grants.
- One process gets at most 30 seconds wall time, 31 seconds CPU, 512 MiB
  address space, 64 open files, 4 MiB frames and no core dump allowance.
  Smaller declarations apply. The host still checks deadlines, output,
  request consumption and process group cleanup. Only `linux-confined-v1`
  accepts the separately declared cgroup quota. The admission policy
  prevents descendants through its syscall filter.

The operator must protect the package and runtime from mutation, including
during the final digest check and spawn. The kernel, trusted runtime paths
and policy installation remain premises. This protection does not hide
file metadata, process identifiers, timing or hardware side channels.
It grants no publisher authority and cannot certify a verdict.

## Evidence

[AdmittedIsolation](../../../proof/QCore/AdmittedIsolation.lean) models
profile selection, the preconditions for recording enforcement and the
native syscall decisions. The [quota model](../../../proof/QCore/ProcessQuotaPlan.lean)
includes the fourth profile. Correspondence to Rust, BPF and kernel behavior
remains an explicit assumption.

The [verified fixtures](../../../crates/qcore-verifier-host/tests/support/admitted_isolation.rs)
exercise a shell and a [native Rust checker](../../../crates/qcore-verifier-host/tests/support/isolated_checker.rs).
The checker consumes the request, reads its own executing image and a
package frame, and responds after checking denials for outside reads,
writes, inherited descriptors, Internet and local sockets, IPC, signalling,
session changes and fork. Separate cases cover forced missing Landlock,
a legacy control, builder order, links, excessive deadlines, unverified
packages and a failed exec.

Development logs are under `private/provider-launch-isolation/` in this
worktree. The first submodule setup hit a read-only checkout. Initializing
from the pinned local libevent checkout succeeded (`submodules.log`, exit 0).
Cargo check and Clippy exited 0 (`check.log`, `clippy-dev.log`). A first
filtered host run exited 101 when Ubuntu's cat tried to resolve a procfs
link (`isolation-1.log`, 8 passed, 1 failed). A shell builtin now emits
the frame and readlink stays blocked. The next four isolation tests passed
(`isolation-2.log`, exit 0). The failed-exec and direct self-image probes
each passed once (`failed-exec.log`, `native-image.log`, exits 0).
The first Lean build exited 1 on simplification errors. The corrected build
passed (`lean-1.log`, `lean-2.log`). The LLP64 fixture scan found no hazards
(`fixture-scan.log`, exit 0).

### Scoped gate

The [command record](scoped/gate.json) preserves the selection and step
exits with worktree-relative log paths. The initial
`python3 scripts/gate_scope.py --base 9b36d51bb --out private/provider-launch-isolation/gate`
started on `e3fc68f9f` and exited 1 solely because the Python report-index
check failed (one failure in 922 tests). While the Rust suite was queued,
`python3 scripts/build_docs_index.py` regenerated the indexes (exit 0,
`index.log`, commit `b00ad815b`). The full Python step with the card base
then passed all 922 tests (exit 0, `python-corrected.log`).

The remaining eight steps exited 0. The Rust runner selected eight packages
and seven measure targets and reported 307 units, 314 summaries, 3,768
passed, 0 failed, 10 ignored, 0 measured and 0 filtered out. The 17
confined-process tests include all five new cases. The standalone-host
closed-input deadline and large-response control passed. All 651 Lean
audits, both reevaluation probes, submodule status, formatting and both
Clippy steps passed. No provider workspace gate was selected on this card.
Raw logs remain in `private/provider-launch-isolation/gate/`.

## Follow-ons

`W45-PLUGIN-EXECUTION-PROFILE` retains the question of configurable policies
for operator-managed bindings. The admission policy is deliberately fixed.
`W45-SUBCOMMAND-CONFINEMENT` covers a separate launcher. Other target
architectures need their own tested syscall tables. This card changes no
corpus inputs, live evaluation profile or shipped contract.
