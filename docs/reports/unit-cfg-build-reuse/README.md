# UNIT-CFG-BUILD-REUSE: one CFG build for equal inputs

Base `61766de60`. Follow-up: UNIT-DERIVATION-REPEATS-CFG-BUILDS.

## Prediction (written before any code change)

A side tree of the base logged every CFG build of `rdkafka_admin.c` with a
digest of each input: function, token stream, resource environment, the two
return admissions, the contract given for the own body, and the slot under
validation. First pass over the unit, 3,403 builds of 414 functions:

| Inputs compared | Repeats | Share of build time |
|---|---:|---:|
| all of them | 2,458 | 79 % |
| all, and the `effective-type` premise scope | 2,136 | 65 % |
| all but the environment | 2,808 | 85 % |

Equal inputs are common, so reuse is worth building. The premise scope is read
by the dataflow analysis, not by a build, so it need not be a key part; the
change must prove that per build, not assume it. A repeat is never more than
three distinct keys behind the build it repeats, so a cache of eight entries
holds every one.

Predicted for `rdkafka_admin.c`:

* builds per pass: 3,403 to 945 (2,458 answered by an earlier build);
* the 338 final-row builds stay, because the environment then holds summaries
  the derivation's builds did not have, and so does one build per route that
  rewrites the stream or changes the environment;
* time on a quiet host: about 1,287 s to 330-420 s, both passes included (the
  review-standing pass opens its own cache and shares nothing with the first);
* no report byte moves.

It would be wrong if comparing keys cost more than about 10 ms a build, or if
most builds read state outside the key and so could not be kept.
