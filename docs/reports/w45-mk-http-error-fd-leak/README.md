# W45-MK-HTTP-ERROR-FD-LEAK: native observation of `mk_http_error`'s audited leak

USER DECISION 2026-12-03: "This should be launch and point out the defect
lines which is only from the quirin auditing system. Don't raise issue from
just reading and thinking by only of you." This card checks the provisional
`Unsafe` that W45-FB-BACKLOG-CUSTODY recorded
([report](../archive/waves-40-47/w45-fb-backlog-custody/README.md)) against
the analysed build. It changes no analyser, rule, contract, provider or Lean
file. Nothing was raised upstream. This is not an upstream defect claim.

**Classification: validated reachable violation in this build.** That holds
only for Fluent Bit 046accf6's `lib/monkey/mk_server/mk_http.c`, compiled from
the prepared tree by the production compile command the audit recorded, and
driven by the harness below. It says nothing about any upstream release.

## 1. Audit (base 28c7684c6, Fluent Bit 046accf6)

**What ran.** The opt-in current route (`--monkey-linked`) ran over this
host's prepared tree `private/fb-046accf6` (read only), using a release
`quirin-audit` built from a `git archive` of 28c7684c6.

* Scripts: [run.sh](scripts/run.sh) and
  [opt-in-current.sh](scripts/opt-in-current.sh). The second is
  CFL-SDS-PRINTF-SLOT-MOVE-FORMS' copy, unchanged.
* Binary SHA-256: `70e1efabbbddba6f69ef80ba828f000b5a16979d91e88e407aa99adebaa81b06`.
* Exits: build 0, route 0, gate slot 0. Run time 01:47:39Z–02:37:45Z.

The entry was recorded on the pinned corpus at 66910c10, whose inputs this
host lacks. The tree audited here is 046accf6.

**The row's text and source.** The raw source of `mk_server/mk_http.c` is
byte-identical in both places:
`lib/monkey/mk_server/mk_http.c` (the unit the audit analysed) and the
standalone `monkey/monkey-source` copy. Both have SHA-256
`7e2a84eb42fdebfebdf7e4d2c1afe003d15b030b70d73dd38e30474f0afedb46`.

**Extract.** [scripts/extract.py](scripts/extract.py) copies the extract
verbatim into
[artifacts/audit-extract-base.json](artifacts/audit-extract-base.json). That
file also records the SHA-256 of the report and console it read. Each value
below is quoted from it.

* `units[0].status` of `lib/monkey/mk_server/mk_http.c` (library `monkey`):
  `"Unsafe"`.
* `units[0].diagnostic_counts`:
  `{"leak": 1, "unknown_alias": 131, "unsupported": 227}`.
* Console line 904: `  monkey/lib/monkey/mk_server/mk_http.c: Unsafe (26/26)`.
* Console line 905: `    resource diagnostics: leak=1, unknown_alias=131, unsupported=227`.
* Console line 1009, which counts this unit's `Unsafe` among the
  provisional ones: `current revision: 180 source file(s), 181
  configuration(s): 9 Safe / 0 Pending / 7 provisional Unsafe / 161 Unknown
  / 4 data-only / 0 gateway failures`.
* `mk_http_error` has one row. Its `status` is `"Unsafe"`, and
  `contract_dependencies.declarations` is `["mk_mem_free", "open"]`.

**The leak leaf.** `diagnostics[8]` is the row's only violation-class leaf,
and the only `leak` in the unit:

```json
{
 "category": "leak",
 "description": "live obligation acquired at lib/monkey/mk_server/mk_http.c:1301",
 "line": 6456,
 "origin": "lib/monkey/mk_server/mk_http.c:1315"
}
```

**Defect lines.** These are the only two locations the audit names. Each is
quoted from the source only because the audit names it:

| audit field | location | source text |
|---|---|---|
| leak `description` (acquired) | `lib/monkey/mk_server/mk_http.c:1301` | `            fd = open(entry->real_path, server->open_flags);` |
| leak `origin` (still live) | `lib/monkey/mk_server/mk_http.c:1315` | `            return MK_EXIT_OK;` |

**What the report does not give.** It has no separate witness-path field. The
leaf names the acquisition and the exit where the obligation is still live,
and nothing more.

**The other 39 leaves** are `unsupported` or `unknown_alias` (uncontracted
calls, `sr` identities, indirect accesses). They are Unknown-class, not
defect lines, and they are listed verbatim in the extract.

**Verdict contract.** `hypothesis_context` records the following (the scope
is the unit's 26 functions; see the extract):

* artifact: `monkey/lib/monkey/mk_server/mk_http.c#mk_http_error`
* property: `resource-custody.v1`
* semantic profile: `37309028…`
* bounds: `existing gateway budgets; no new hypothesis discharge`
* assumptions: `c230d1c0…`
* evidence version: `contract-hypothesis-graph.v1:28c7684c6e…`

The row is still provisional `Unsafe` at this revision, so steps 2 and 3
apply.

**Other routes.** The fluent-bit-system route is not a Monkey route: its
selection has no `lib/monkey` unit, so it was not run for this row. Pinned
routes (`quirin-audit measure --declared`) cannot run on this host and were
not attempted. No figure is fabricated for either.

## 2. Native observation with a control

**Build.** The unit row's `compile_configuration` names the configuration
the audit analysed: Fluent Bit's production compile database,
`fluent-bit-clang-production/compile_commands.json`, entries under
`lib/monkey/`. The 28 standalone Monkey units are replaced by these in
`--monkey-linked`.

* [harness/build_monkey.py](harness/build_monkey.py) recompiles 32 Monkey
  translation units from that database: `mk_server` (22), `mk_core` (7),
  `rbtree`, `regex` and `co`. Each command runs unchanged except for an
  absolute `-o` under `private/native/<run>/obj` and, for the sanitizer
  build, `-fsanitize=address -fno-omit-frame-pointer`.
* For `mk_http.c`, a check of the recorded argv against the audit's
  `compile_task_identity.arguments` printed
  `argv equal except -o: True appended: ['-fsanitize=address',
  '-fno-omit-frame-pointer']`. The plain build printed `appended: []`.
* Nothing is written in the prepared tree: `find … -newer` over
  `private/fb-046accf6/monkey` came back empty, and the hashes are unchanged.

**The harness.** [harness/fd_harness.c](harness/fd_harness.c) is built by
[harness/build_harness.py](harness/build_harness.py). That script takes the
`-I`, `-D` and `-std` flags verbatim from the audited `mk_http.c` command, so
the harness sees the unit's own structure layouts. The harness:

1. builds its state with Monkey's own constructors:
   * `mk_server_create()`, which sets `workers = 1` and
     `open_flags = O_RDONLY`;
   * `mk_clock_sequential_init()` and `mk_cache_worker_init()`;
   * `mk_vhost_read()` on a site file whose `[ERROR_PAGES]` maps 404 to
     `404.html` in the document root;
   * `mk_http_session_init()` and `mk_http_request_init()`;
2. counts `/proc/self/fd`;
3. calls the real `mk_http_error(MK_CLIENT_NOT_FOUND, …)`;
4. counts again;
5. runs Monkey's own `mk_http_request_free()` and counts a third time.

**What the harness supplies itself.** Only two things, both stated in the
source:

* **The scheduler connection.** It is set the way `mk_scheduler.c` sets one,
  on one end of a `socketpair(2)`. The pair is opened before the first count,
  so it is not part of any delta.
* **The network layer.** Its write and writev bodies are liana's
  (`send(2)`, `mk_iov_send`), because the audited configuration compiles no
  network plugin. The session is marked `close_now`, so `mk_http_request_end`
  needs no scheduler worker.

The audited arm returns at :1315 before it reaches any of this transport.
Only the control arms, which fall through to the built-in page, write
through it.

**Runs.** [harness/native.sh](harness/native.sh) runs each mode three times,
each in a fresh work directory:

```sh
sh docs/reports/w45-mk-http-error-fd-leak/harness/native.sh linked-asan-1 --asan
sh docs/reports/w45-mk-http-error-fd-leak/harness/native.sh linked-plain-1
```

The modes:

* `page`: the audited custom-error-page arm.
* `page-absent`: the same `[ERROR_PAGES]` entry, but the file is absent.
* `no-page`: no `[ERROR_PAGES]` section.

The full output is in
[artifacts/native-results.txt](artifacts/native-results.txt). Builds exited
0. All 18 runs exited 0 with empty stderr, so ASan and LSan reported
nothing.

| build | mode | runs | fds before → after | delta | new descriptor | after `mk_http_request_free` |
|---|---|---|---|---|---|---|
| audited config, ASan/LSan | `page` | 3/3 | 11 → 12 | **+1** | `11 -> …/work-page-N/404.html` | 12 (+1) |
| audited config, ASan/LSan | `page-absent` | 3/3 | 11 → 11 | 0 | none | 11 (0) |
| audited config, ASan/LSan | `no-page` | 3/3 | 11 → 11 | 0 | none | 11 (0) |
| audited config, plain | `page` | 3/3 | 11 → 12 | **+1** | `11 -> …/404.html` | 12 (+1) |
| audited config, plain | `page-absent` / `no-page` | 3/3 each | 11 → 11 | 0 | none | 11 (0) |

**What the runs show.**

* In every `page` run, `mk_http_error` returned 0.
* In every run, the request's `file_fd` and `in_file.fd` read `-1` after the
  call.
* On the audited arm, the descriptor that is new after the call is the error
  page, and it is still open after Monkey's request teardown.
* Both controls left the count unchanged.

**Standalone configuration (supplementary, not the evidence).** The same
harness was also built from the standalone `monkey-build` database
(`MONKEY_DB=…`, runs `asan-3` and `plain-1`, which also needs that build's
libevent backend). It gives the same pattern: 15 → 16 on `page`, 15 → 15 on
both controls.

An earlier attempt, before the transport was added, crashed on the control
arms at `mk_http.c:1403`, because the connection had no network layer. It is
kept in `private/native/asan-1`, not used as evidence, and superseded.

## 3. Classification

**Validated reachable violation in this build.**

* **Audit side.** The audit's leak leaf (acquired :1301, live at :1315) is
  on the custom-error-page arm.
* **Native side.** That arm, driven natively in the audited configuration,
  leaves exactly the error-page descriptor open after return, and after the
  request is freed.
* **Control.** The same harness with the page absent, or with no page
  section, leaves the count unchanged.

This validates the violation only for the pinned 046accf6 build and this
harness. It is not presented as an upstream defect, and nothing was filed
anywhere outside this repository. The source comment beside :1301 was not
used as evidence.

**The audit itself.** No finding: the witness's two lines lie on a path the
harness took.

## Measurement and gate

**Prediction against measured.** [PREDICTION.md](PREDICTION.md) predicted no
move on either route.

* The base 28c7684c6 ran in full (§1).
* **The tip 6d382cb1c did not run to completion.** Its archive was extracted
  and its release binary built (exit 0, SHA-256 `d3f1092a…`; the binary
  differs from the base's only through the paths it embeds). Its audit then
  waited at position 12 of the audit-slot queue, behind other cards' runs of
  about 50 minutes each.
  * I stopped it while it was still queued: it never started, so it was not
    stopped mid-run and nothing failed.
  * Running it would add no evidence.
    `git diff --name-only 28c7684c6 6d382cb1c` lists only files under this
    report directory, which no route reads. So the tip's analyser, contracts,
    providers and profiles are byte-identical to the base's.
  * No tip figure is claimed: the prediction's `none` is supported by this
    identity, not by a measured comparison.
* The system route was not run (see §1).

**Gate.** The scoped gate is in [gate.json](gate.json), and its commands and
exits are in the hand-back. Tracked changes are this directory only. Windows
Clippy over the base workspace exited 0.

## Increment

The paragraph is in [integration-amendments.json](integration-amendments.json).
The amendment retires `W45-MK-HTTP-ERROR-FD-LEAK`, because the entry's own
DISCHARGE is met: "a native observation with a control on a bound build".
