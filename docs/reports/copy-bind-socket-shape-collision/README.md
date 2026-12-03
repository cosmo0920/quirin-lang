# `COPY-BIND-SOCKET-SHAPE-COLLISION` — the copy bind and the socket creation form told apart by the token

**Card:** `COPY-BIND-SOCKET-SHAPE-COLLISION` · **Base:** `6912ac342` (r122) ·
**Semantic commit:** `9043a8dae` · **Date:** 2026-12-03 ·
**Follow-up retired:** `COPY-BIND-SOCKET-SHAPE-COLLISION`
(recorded by `OWNED-FIELD-ROUTE-REACH`,
[report](../archive/language-and-tooling/owned-field-route-reach/README.md) §§2, 5).

**Headline.** Discharge (a), a structural guard. The entry described the
collision as a dispatch-order hazard; the probes found it **live at the
base**: a module that binds a transport word had `let c = tcp;` classified as
`source.socket.v1`'s creation form by the `Q015` gate and, in the same module,
**admitted as a copy of the binding** by three routes (buffer, scoped tasks,
scalar calls). The two shapes are now told apart by the token `tcp`/`udp`
(reserved since `QUIRIN-SOCKET-V1`), whatever route a module reaches. No word
reserved, no code allocated; every one of the tree's 814 `.qr`/`.qv` programs
keeps its selected profile, its diagnostics and its emitted C **byte for
byte**. Lean `QCore.CopyBindSocketShape`.

## 1. The entry, verified against the code

* **The two pinning tests exist**, in `compiler/tests/owned_field_route_reach.rs`
  (`the_socket_routes_creation_form_is_untouched`,
  `the_composed_string_route_keeps_its_own_refusal`), not under `crates/`; the
  entry never said `crates/`, so it was not stale on this point.
* **The count is stale.** OWNED-FIELD-ROUTE-REACH's own census script
  (`scripts/census.py`, re-run at the base and at the tip,
  [evidence/census-base.txt](evidence/census-base.txt)) scans **814** files
  (the tree has moved to `.qr`/`.qv`) and counts **42** occurrences of
  `let NAME = NAME;` in **27** files, not 29 in 14: the 29 creation forms
  (13 in CT42, 16 in `examples/{sockets,http,events}`, 14 files) plus 13 that
  postdate the entry — six record-survey copies (`usable_records/survey/*_copy`,
  buffer, extern, FFI, scalar and task routes), six bit-field layout bindings
  (`let flags = Flags;`, `bitfield_concurrency/`, `ct/CT10/`) and one
  quant-variant alias (`let alias = p;`). The shape is therefore read by
  several routes' readers, not by the buffer route alone, which is why the
  guard's first half sits before routing rather than in one reader. The
  selected profile of every one of the 27 files is in
  [evidence/byte-identity.json](evidence/byte-identity.json)
  (`census_occurrence_files`).
* **The hazard is live, not prospective.** Probe programs (none in the tree),
  base release `quirin check`, [evidence/probes-base.txt](evidence/probes-base.txt):

| Probe | Route reached | Base | Tip |
|---|---|---|---|
| `p2b` `let tcp = 5; let b = bytes(1); let c = tcp;` + `std.socket` | buffer | **admitted** (a copy of `tcp`) | `Q020` |
| `p10` `let tcp = p; let q = tcp;` in a task module | std-io-tasks | **admitted** | `Q020` |
| `p11` the same in a two-function record module | scalar-calls | **admitted** | `Q020` |
| `p12` a parameter `tcp`, `let v = tcp;` | scalar-calls | **admitted** | `Q020` |
| `p14` `type tcp { x: i32 }`, `let p = tcp { x: 1 };` + `std.socket` | buffer | admitted | `Q020` |
| `p1`/`p7`/`p3b` buffer module, `let s = tcp;` (`udp`), `tcp` unbound | buffer | `Q052` "not a check-time-constant integer" | `Q051` naming the creation form |
| `p3` record module creating and closing a socket | buffer | `Q051` (`close`) | `Q051` (the creation) and `Q051` (`close`) |
| `p2`, `p4`, `p5`, `p6`, `p8`, `p9`, `p13`, `p15` | — | unchanged | unchanged |

`p14` is the import gate and the buffer reader disagreeing the same way: the
gate classifies `let p = tcp { … }` as a creation (`socket_use` reads only the
word after `=`) while the record reader reads a construction. It now refuses
at the declaration name. The prediction named four admitted modules; this
fifth, and `p3`'s second diagnostic, were not predicted.

## 2. The guard

**Why (a).** The distinguishing token already exists and is reserved, both
halves are a few lines at existing refusal points, and a guard that holds
before routing covers every reader — including the task, scalar-call and
record readers the entry did not know about. An enumerating test (b) would
pin today's 42 occurrences but would not have caught `p2b`–`p12`, which are
admitted programs whose route the test would have asserted correctly.

* **Module half** — `qcore_frontend::copy_bind_shape::created_word_spelled_elsewhere`,
  hooked in `compile_elaborated_source` immediately after
  `route_selection::ambiguous_selector_use` (driver hook: 5 lines). A module
  that spells the creation form `let NAME = W;` (`W` ∈ {`tcp`, `udp`}, the
  window `source_socket::socket_uses` calls `Create`, pinned by a unit test
  against that classifier) and spells `W` as any other word token — a `let`
  binding, a parameter, a declaration name, a use — refuses at `Q020` at the
  other spelling. **Condition extension** of the route-selection `Q020`
  condition ("names both, refused rather than routed"). In every admitted
  module a created transport word is bound nowhere, so no reader on any route
  can resolve it as a copy source.
* **Reader half** — `source_std_buffer::lower_let`'s copy arm reads its source
  only when `copy_bind_shape::is_creation_word` is false; otherwise `Q051`,
  "``let NAME = tcp;`` is `source.socket.v1`'s creation form, not a copy bind".
  **Condition extension** of the buffer route's `Q051` shape condition.

The copy bind stays out of `buffer_use`; route selection and the composed
string route are untouched (both pins still pass).

**Lean** (`proof/QCore/CopyBindSocketShape.lean`, audited in
`proof/AuditCopyBindSocketShape.lean`; no `sorry`, no project axiom): the
socket and copy readers claim disjoint, covering source sets
(`the_readers_claim_disjoint_sources`,
`every_source_is_claimed_by_exactly_one_reader`); under the guard a created
word is never bound (`a_created_word_is_never_bound`), so **no** reader — any
`Reader` resolving through the module's binders — resolves it
(`no_reader_resolves_a_created_word`), and on any route, socket or not, a
creation is never an admitted copy
(`whatever_the_route_a_creation_is_never_an_admitted_copy`); the measured
collision fails the guard (`binding_a_created_word_is_refused`) and a socket
program passes it (`a_socket_program_passes`). Premises (trust boundary 28):
the Rust guard scans every retained word token, so every binder is an
occurrence; a copy reader resolves through binders only.

**Tests** (in existing binaries; no new root test binary): four unit tests in
`copy_bind_shape` (token set; agreement with `socket_uses`; every other
spelling refuses — `let`, parameter, record name, use; no-collision modules
untouched), and two end-to-end tests in `owned_field_route_reach.rs`
(`a_created_transport_word_spelled_elsewhere_is_refused_on_every_route`,
four routes each against a renamed control that is admitted;
`the_buffer_route_never_reads_a_transport_word_as_a_copy`).

## 3. No program moved: the byte-identity check

Every tracked `.qr`/`.qv` file (814; there are no `.qcore`/`.qc` files left)
was compiled alone on base and tip, each from its own `git archive` tree and
its own release build, two ways
([scripts/](scripts/), digests in [evidence/byte-identity.json](evidence/byte-identity.json)):

* through the library entry the CLI uses (`scripts/profile_probe.rs`, built per
  tree by `scripts/mk_probe.sh`): selected `SourceExecutionProfile`, result
  profile, emitted-C length and reference observation per admitted file, every
  diagnostic (code, pass, location, message) per refused file, and the emitted
  C — 501 admitted on 22 profiles, 313 refused, 187 C files;
* through the CLI (`scripts/cli_run.py`): `quirin check` and `quirin emit -o`
  exit, stdout and stderr per file, and the emitted C.

Base and tip are identical on all four artifacts (summary SHA-256
`bcf8d3b1…`, C tree `c136c686…` on both, CLI log `984de3b7…`), checked by
`scripts/byte_identity.py` (exit 0). The census re-run at the tip is
byte-identical to the base's.

## 4. Fluent Bit and the routes

The change touches no C-gateway or contract-loader code. Opt-in `current
--monkey-linked` over `private/fb-046accf6`, base `6912ac342` and tip
`9043a8dae` each from its own archive and release `quirin-audit`
(`scripts/opt-in-run.sh`). **Incomplete.** Tip (`9043a8dae`): exit 0,
Safe / Pending / Unknown / Unsafe = 1,223 / 2 / 3,571 / 8. Base: the first run
failed before measuring (the side tree's `opt_in_providers.py` had moved to
`docs/reports/archive/contracts-and-premises/`; refusal "a contract load path
is given but no provider is selected"); the rerun with the helper restored at
its old path in the private side tree was **stopped at the coordinator's
freeze** before it finished. No base figure exists, so no row comparison is
claimed; the integrator's landing gate replaces it. The system-slice route was not run:
it measures C rows only and this card has none. Pinned routes
(`quirin-audit measure --declared`) cannot run on this host and were not run;
nothing is claimed for them. Prediction (`PREDICTION.md`): no row on any
route.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 6912ac342
--out private/gate` at `9043a8dae`, exit 1 (log `private/gate/gate.json`):
submodules 0; fmt 0; clippy (11 packages, all targets) 0 and
`quirin-audit-plugin-measure` tests 0; both reevaluation probes 0; Lean
`check_lean_audits.py` 0 at **576** audits (575 + `AuditCopyBindSocketShape`);
Rust suite 682 units, **9,220 passed, 1 failed**, 24 ignored; Python 844 tests,
1 failed.

* The Rust failure is a **base failure**, not this card's:
  `qcore-audit::libcurl_user_crate_versions::the_libcurl_ranges_follow_the_audited_curlver_header`
  (`Safe` where the pin expects `Unknown`) fails identically on a
  `git archive 6912ac342` tree. It is the host-dependent libcurl pin this
  host's newly installed libcurl headers break; the libcurl test fix queued
  in r123 (`CALL-BOUNDARY-ACCEPTANCE-HARNESS`) addresses it.
* The Python failure was this card's: `docs/reports/INDEX.md` was stale for the
  new report directory. Fixed by `python3 scripts/build_docs_index.py`; the
  suite then passes in card mode (`QUIRIN_CARD_GATE_BASE=6912ac342`, as the
  gate runs it): 844 tests, OK.

Also run: Windows-target Clippy (`--workspace --all-targets --target
x86_64-pc-windows-msvc --keep-going -D warnings`, through `gate_slot`) exit
**0**; the Windows simulation (a `QCORE_CLANG` wrapper adding
`--target=x86_64-pc-windows-msvc`, `Model::HOST` forced to `Llp64` in an
archive tree, reverted) over the touched test binaries:
`owned_field_route_reach` 21 passed, `copy_bind_shape` units 4 passed. No
gateway test was touched; the LLP64 fixture scan over the changed tests exits
0 (0 counted). `scripts/check_report_hygiene.py` passes.

**Frozen before completion.** The coordinator froze the card (USER DECISION
2026-12-03, r123 landing) before the rebase it had asked for. The branch stays
on `6912ac342`. The byte-identity check (§3) and the gate (§5) were run against
`6912ac342`, not against a newer main, and the base opt-in run is unfinished.

## 6. Ownership and hook points

* new: `crates/qcore-frontend/src/copy_bind_shape.rs`,
  `proof/QCore/CopyBindSocketShape.lean`, `proof/AuditCopyBindSocketShape.lean`;
* hooks: `crates/qcore-verification/src/driver.rs` (`compile_elaborated_source`,
  5 lines after `ambiguous_selector_use`), `crates/qcore-frontend/src/source_std_buffer.rs`
  (copy arm of `lower_let`, 15 lines; module doc), `crates/qcore-frontend/src/lib.rs`
  (one `pub mod`);
* tests: `compiler/tests/owned_field_route_reach.rs` (two tests, one doc comment);
* rule text amended in place: `docs/agents/source-routes.md` (14 census entry
  of OWNED-FIELD-ROUTE-REACH; 14 selector arms), `docs/agents/buffers-records.md`
  (15k amendment), `docs/agents/diagnostics.md` (amendment), spec §L21
  (`Q020` route-selection bullet; the `Q051` copy-bind parenthetical);
* generated: `proof/QCore.lean`.

## 7. Follow-ons

None registered. Two observations, recorded here and not tracked:
`socket_use` classifies a statement by the word after `=` alone, so
`let p = tcp { … }` and `let s = tcp + 1;` are "creations" to the import gate
(the guard refuses the first when `tcp` is declared; the second is refused
on the socket route at `Q080`; other routes were not probed for it); and `let tcp = 5;` binding a reserved word remains
admitted wherever no creation spells it, as before.
