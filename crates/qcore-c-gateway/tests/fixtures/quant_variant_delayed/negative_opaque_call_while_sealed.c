/* SPDX-License-Identifier: Apache-2.0 */
/* Card QV10 negative fixture: uncontracted/opaque call while variant is sealed. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
void unknown_side_effect(void);
int qv_take(void *ctx, void *p);

int subject_opaque_call_while_sealed(void *ctx) {
    void *p = qv_alloc();
    int rc = qv_take(ctx, p);
    unknown_side_effect();
    if (rc != 0) {
        qv_free(p);
    }
    return rc;
}
