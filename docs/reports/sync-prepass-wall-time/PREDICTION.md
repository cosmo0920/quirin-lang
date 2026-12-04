# SYNC-PREPASS-WALL-TIME: prediction

Frozen after the probe (`f50a02f1f`) and before the change and any tip
measurement. Base `f1ddac93f`.

## What the probe found

Stack samples of the probe (`examples/sync_prepass_probe`, base census code,
the full Fluent Bit 1a9b0d532 database; gdb attached to a process that allowed
it with `PR_SET_PTRACER`) put the pre-pass inside
`condvar_join_census::census`, in the C5 path reader's test-root run
(`run_root` -> `block`/`stmt` -> `expression` -> `run_function`, four to
five callee frames deep), cloning and comparing `Global` path states and
inserting them into state sets. The loop-owner census and the file reading
had already finished by the first sample (about 22 s in). A test root runs
with no step budget (`budget: None`), and each callee is re-read once per
incoming state, although states that differ only in the caller's locals
enter the callee with the same `Global`; the database's last 421 entries add
Fluent Bit's `tests/internal` (110 files, the only ones in the database with
a `TEST_LIST` table), whose entries are the census's only test roots.

## The change

Memoise `run_function` within one unbudgeted C5 run, keyed by callee, call
stack and entry `Global`, cleared when the root publishes a name. A data
structure change: the reader computes the same states, readings and verdicts.
Budgeted runs (spawned entries, lifecycle clause checks) are untouched.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

No verdict, status, diagnostic, leaf or count moves on any route; the pinned
routes cannot run on this host (`measure --declared` refuses), and the
content changes are none.

## Predicted figures

* **Pre-pass alone, full database.** Base: does not finish within 2 h
  (the measure card's > 7,518 s). Tip: under 10 minutes, with the
  loop-owner census and file reading under 30 s and the C5 reader the rest.
* **Identity.** Every `10p` and `10q` site decision (file, line, function,
  callee, full verdict) and the `RunSyncFacts` pairs and premises are
  byte-identical base vs tip wherever base finishes; on the full database,
  if base cannot finish, on the largest cut both finish.
* **Full opt-in current run at the tip** (`--monkey-linked`, 16 jobs): 40-60
  minutes (the measure card's run without the sync modules took 39 min, plus
  the pre-pass), every report artifact byte-identical to a base run apart from
  wall-clock fields wherever a base run finishes.
