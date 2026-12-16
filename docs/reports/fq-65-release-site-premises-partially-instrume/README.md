# FQ-65: RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED

Card FQ-65 of the rolling follow-up queue (Batch N, triaged by
[FT-1](../ft-1-followup-triage/README.md): effort S, area gateway, no
dependency). Base `04699617c`. Gateway rule
[10b](../../agents/gateway.md#constraint-10b); no new rule id. Source of the
follow-up:
[STABILITY-REEVAL-2](../archive/language-and-tooling/stability-reeval-2/README.md).

## Prediction (committed before the census was measured)

The census is a measurement behind an off-by-default feature, so it moves no
verdict by construction. What it is predicted to show over the production
`--fb-plugin` route at main's Fluent Bit pin `da48bebb`:

1. `contained`, `field_links` and `conditional_replacements` are the blocker at
   **zero** reached gates. Nothing in the earlier censuses reached them, and the
   shapes that set those maps (container stores, admitted field stores, pending
   conditional replacements) are not ones the conditional-release route sees.
2. `nullable_site` holds at **every** reached gate, as it did at all 14 in the
   wave-35 and JOINED-PROVENANCE-CALL-FRAMES censuses, so no gate has an empty
   blocker set and no conditional release settles.
3. Repairing naming alone (CALL-FRAMES) settles nothing: every gate the facts
   name is still blocked by `nullable_site`
   (`QCore.ReleaseSitePremises.naming_alone_cannot_settle_a_nullable_site`).

The rest of this report is written after the measurement.
