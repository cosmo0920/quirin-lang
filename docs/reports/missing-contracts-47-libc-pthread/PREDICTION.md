# MISSING-CONTRACTS-47-LIBC-PTHREAD prediction

Written after the probe (`084bb8b1b`) and before any change, on base
`79563be2f`. This is a prediction, not a measurement.

The audit of the ten row-47 candidates against the POSIX/glibc contract and
the landed specification finds no candidate declarable in resource contract
v1 on this base (the reasons are in the report): `pthread_mutex_init`,
`pthread_mutex_destroy`, `pthread_mutexattr_init`, `pthread_attr_init`,
`pthread_attr_destroy` and `pthread_condattr_destroy` open or close an
in-place lifecycle outside the closed in-place kind set (C04.6.1);
`pthread_mutex_trylock`, `pthread_cond_broadcast` and `pthread_create` are
named intentionally undeclared by C04.10; `pthread_exit` is in the loader's
`UNDECLARABLE_C_NAMES` (C04.3.3). The card therefore adds no declaration
and changes no provider file, analyser code, rule or Lean.

The probe ([run/probe-system-refs.txt](run/probe-system-refs.txt)) finds one
call of a candidate in the eight fluent-bit-system units:
`src/flb_task.c:503` `pthread_mutex_init(&task->lock, NULL)`. It stays
uncontracted, so no system row can move:

```measure-prediction
route system
none
```

No opt-in current, corpus or slice row can move either: every candidate's
call stays `call to uncontracted function`, exactly as on the base.
