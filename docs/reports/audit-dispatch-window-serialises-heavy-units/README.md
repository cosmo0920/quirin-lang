# AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS

Base `f1ddac93f`. Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e`
prepared inputs (shared, read only). User decision 2026-12-04: "launch the
sync pre-pass and dispatch-window cards".

## Probe (base, before any change)

**The window.** `qcore_audit::parallel::run_ordered` starts tasks on `jobs`
threads in the caller's dispatch order (heaviest first by source bytes,
`current_route::task_dispatch`), but a worker may take only an index in
`[frontier, frontier + jobs)`, where `frontier` is the number of results the
consumer has taken (card `62f10abda`, AUDIT-IR-WORKING-SET, "Bound audit
working sets"). Its report states the purpose: bound the products that are
computed but not yet consumed (the earlier four-job OOM receipt), not the rows
a consumer intentionally keeps. At most `jobs` products are started but
unconsumed at once.

**What a retained product is.** The unit phase's consumer
(`current_route.rs`, the loaded-contract and refutation-table phases) calls
`EntryOutcome::park`, which moves the report rows (`units`, `bounds`,
`bounds_evidence`, `null`, `null_evidence`, `callback_members`) into a
postcard spool on disk (`retained_products::Spool`) and keeps only the report
shell, the console text and the counts in memory. So the window bounds the
**unparked** outcomes: rows as `serde_json::Value` in memory, between a
worker finishing a unit and the consumer reaching it. The spools are numbered
in consumption order, so their sizes per unit can be read off disk during a
run without a code change (`scripts/spool_sampler.py`, sampled every 5 s);
the in-memory form is larger than the postcard bytes, so the spool size is a
lower-bound proxy.

**The serialisation** (from AUDIT-WALL-TIME-MEASURE's 16-job device run):
`rdkafka_admin.c` (source rank 0 by bytes, 856 s) held the frontier from
267 s to 1,124 s; `rdkafka_mock_handlers.c` (source rank 5, 863 s) lies
further on in librdkafka's group and was outside the window until then. Both
are among the 16 heaviest sources, as is `rdkafka_metadata.c` (rank 15,
427 s); `rdhttp.c` (237 s) is rank 62.

**Callers.** `run_ordered` serves the `current` route's unit, cross-unit
export and import phases, the configured and pinned routes, the checkpoint
runner, the member pre-pass and the link audit; every caller with a dispatch
order passes `heaviest_first` of source bytes, and the rest pass `None`
(task order).

**Design chosen.** Keep the window and add a heavy lane: the first `jobs`
tasks of the dispatch order may start at any time. The weights are known
before dispatch, so the lane is fixed when the phase begins. Started but
unconsumed products are then at most `jobs` inside the window plus `jobs` in
the lane, `2 * jobs`. With no dispatch order the lane is the first `jobs`
tasks, which the window already admits, so those callers keep the window's
exact rule. Bounding by retained memory instead was not chosen: a product's
size is known only after it is computed, so it cannot decide a start.
